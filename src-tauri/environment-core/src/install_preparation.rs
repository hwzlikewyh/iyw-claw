use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use anyhow::{bail, Context as _, Result};
use chrono::Utc;

use crate::client::FusionClient;
use crate::download::{emit, ensure_cached};
use crate::model::{
    EnvironmentAction, EnvironmentPlan, EnvironmentSnapshot, InstalledComponent, InventoryEntry,
    PreparedComponent, PreparedState,
};
use crate::paths::{slash_relative, Layout};
use crate::{archive, inventory};

pub(super) struct Context<'a> {
    pub layout: &'a Layout,
    pub client: &'a FusionClient,
    pub transaction: &'a str,
    pub platform: &'a str,
    pub current: Option<&'a EnvironmentSnapshot>,
    pub inventory: &'a [InventoryEntry],
    pub repair_components: Option<&'a [String]>,
}

impl Context<'_> {
    pub fn prepare_and_publish(&self, plan: EnvironmentPlan) -> Result<String> {
        let state = self.prepare(plan)?;
        let transaction_dir = self.layout.transaction_dir(self.transaction)?;
        inventory::write_json(&transaction_dir.join("prepared.json"), &state)?;
        let pending = self.layout.pending_transaction();
        fs::write(&pending, self.transaction).with_context(|| {
            format!(
                "write pending environment transaction: {}",
                pending.display()
            )
        })?;
        emit("environment", "prepared", 0, 0);
        crate::progress::prepared(self.transaction);
        Ok(self.transaction.to_string())
    }

    pub fn prepare(&self, plan: EnvironmentPlan) -> Result<PreparedState> {
        let mut components = Vec::new();
        let mut seen = BTreeSet::new();
        for action in &plan.actions {
            if !seen.insert(&action.component_id) {
                bail!("environment plan contains a duplicate component")
            }
            // 办公引擎已链接进主程序，旧环境计划不再下载独立 OfficeCLI。
            if action.component_id == "officecli" {
                emit(&action.component_id, "builtin", 0, 0);
                continue;
            }
            match crate::retry::component(&action.component_id, || self.prepare_action(action))
                .with_context(|| format!("prepare environment component: {}", action.component_id))
            {
                Ok(component) => {
                    emit(&action.component_id, "component-prepared", 0, 0);
                    components.push(component);
                }
                Err(error) if action.optional => {
                    eprintln!(
                        "optional component {} preparation failed: {error:#}",
                        action.component_id
                    );
                    if let Some(component) = self.available_current(action) {
                        emit(&action.component_id, "reused", 0, 0);
                        components.push(PreparedComponent {
                            component,
                            staged: false,
                        });
                    }
                    emit(&action.component_id, "optional-skipped", 0, 0);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(PreparedState {
            transaction_id: self.transaction.to_string(),
            plan_id: plan.plan_id,
            pc_version: plan.pc_version,
            catalog_revision: plan.catalog_revision,
            binding_revision: plan.binding_revision,
            target: plan.target,
            arch: plan.arch,
            created_at: Utc::now().to_rfc3339(),
            components,
        })
    }

    fn prepare_action(&self, action: &EnvironmentAction) -> Result<PreparedComponent> {
        super::validate_action(action)?;
        // 定向修复保留范围外的健康组件，不顺带更新其版本或制品。
        if self
            .repair_components
            .is_some_and(|ids| !ids.contains(&action.component_id))
        {
            let component = self
                .available_current(action)
                .context("unselected component is unavailable; check the environment again")?;
            eprintln!(
                "environment repair: component={}; action=preserve; version={}",
                component.component_id, component.version
            );
            emit(&action.component_id, "reused", 0, 0);
            return Ok(PreparedComponent {
                component,
                staged: false,
            });
        }
        // 其他组件的定向更新可以保留旧驱动，但不能下载或激活未经审核的新驱动。
        crate::computer_driver::validate(action)?;
        if let Some(mut component) = self.available_current(action).filter(|component| {
            component.version == action.version
                && component.component_kind == action.component_kind
                && component.version_id == action.artifact.version_id
                && component.artifact_id == action.artifact.artifact_id
                && component.package_kind == action.artifact.package_kind
                && component.artifact_sha256 == action.artifact.sha256
        }) {
            component.optional = action.optional;
            component.min_os_version = action.artifact.min_os_version.clone();
            emit(&action.component_id, "reused", 0, 0);
            return Ok(PreparedComponent {
                component,
                staged: false,
            });
        }
        if action.action == "keep" {
            bail!("Fusion keep action does not match an available installed component")
        }
        let staged = self.stage(action)?;
        self.describe(action, staged)
    }

    fn available_current(&self, action: &EnvironmentAction) -> Option<InstalledComponent> {
        self.current?
            .components
            .iter()
            .find(|component| {
                component.component_id == action.component_id
                    && self.inventory.iter().any(|entry| {
                        entry.component_key == component.component_id
                            && entry.active
                            && entry.healthy
                            && entry.current_version == component.version
                            && entry.sha256 == component.artifact_sha256
                    })
            })
            .cloned()
    }

    fn stage(&self, action: &EnvironmentAction) -> Result<PathBuf> {
        let cache = self.layout.runtime.join("cache/downloads");
        let archive = ensure_cached(
            self.client.http(),
            &cache,
            &action.artifact,
            &action.component_id,
        )?;
        let staged = self
            .layout
            .transaction_dir(self.transaction)?
            .join("components")
            .join(crate::paths::safe_segment(
                &action.component_id,
                "component",
            )?);
        if staged.exists() {
            crate::retry::file(
                "remove previous component staging directory",
                &staged,
                || fs::remove_dir_all(&staged),
            )?;
        }
        emit(&action.component_id, "extracting", 0, 0);
        archive::unpack(
            &archive,
            &staged,
            &action.artifact.package_kind,
            &action.artifact.file_name,
        )?;
        crate::macos_git::prepare(action, &staged)?;
        Ok(staged)
    }

    fn describe(&self, action: &EnvironmentAction, staged: PathBuf) -> Result<PreparedComponent> {
        let (files, mut entrypoints) =
            inventory::describe_component(self.layout, &action.component_id, &staged)?;
        if action.component_id == "git" && crate::system_compatibility::basic_git_only().map_err(anyhow::Error::msg)? {
            entrypoints.insert(crate::system_compatibility::BASIC_GIT_ENTRYPOINT.into(), crate::macos_git::PROFILE_FILE.into());
        }
        let final_dir =
            self.layout
                .component_dir(&action.component_id, &action.version, self.platform)?;
        Ok(PreparedComponent {
            component: InstalledComponent {
                min_os_version: action.artifact.min_os_version.clone(),
                component_id: action.component_id.clone(),
                component_kind: action.component_kind.clone(),
                optional: action.optional,
                version: action.version.clone(),
                version_id: action.artifact.version_id.clone(),
                artifact_id: action.artifact.artifact_id.clone(),
                package_kind: action.artifact.package_kind.clone(),
                artifact_sha256: action.artifact.sha256.clone(),
                relative_path: slash_relative(&self.layout.root, &final_dir)?,
                entrypoints,
                files,
            },
            staged: true,
        })
    }
}
