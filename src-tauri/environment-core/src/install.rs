use anyhow::{bail, Context, Result};
use chrono::Utc;
use fs2::FileExt;
use std::fs::{self, File, OpenOptions};
use std::io::Write;

use crate::activation;
use crate::client::FusionClient;
use crate::download::emit;
use crate::inventory;
use crate::model::{EnvironmentAction, EnvironmentSnapshot, ResolveRequest};
use crate::paths::{platform, Layout};

#[path = "install_preparation.rs"]
mod preparation;

pub fn prepare(app_version: &str) -> Result<String> {
    prepare_selected(app_version, PrepareOptions::default())
}

pub fn prepare_defaults(app_version: &str) -> Result<String> {
    prepare_selected(
        app_version,
        PrepareOptions {
            initialize_defaults: true,
            ..Default::default()
        },
    )
}

pub fn prepare_repair(app_version: &str, components: Option<&[String]>) -> Result<String> {
    prepare_selected(
        app_version,
        PrepareOptions {
            full_check: true,
            repair: true,
            repair_components: components,
            ..Default::default()
        },
    )
}

pub fn prepare_computer_driver(app_version: &str) -> Result<String> {
    prepare_selected(
        app_version,
        PrepareOptions {
            full_check: true,
            computer_driver: true,
            ..Default::default()
        },
    )
}

#[derive(Default)]
struct PrepareOptions<'a> {
    initialize_defaults: bool,
    full_check: bool,
    computer_driver: bool,
    repair: bool,
    repair_components: Option<&'a [String]>,
}

impl PrepareOptions<'_> {
    fn inventory(
        &self,
        layout: &Layout,
        current: Option<&EnvironmentSnapshot>,
        restore_all: bool,
    ) -> Vec<crate::model::InventoryEntry> {
        match self.repair_components.filter(|_| !restore_all) {
            Some(components) => {
                inventory::selected_installation_inventory(layout, current, components)
            }
            None => inventory::installation_inventory(layout, current, self.full_check),
        }
    }

    fn validate_driver(&self, plan: &crate::model::EnvironmentPlan) -> Result<()> {
        if self.computer_driver
            && !plan
                .actions
                .iter()
                .any(|action| action.component_id == "cua-driver")
        {
            bail!("Fusion 当前应用版本尚未发布 cua-driver 组件，请更新环境分发绑定")
        }
        Ok(())
    }
}

fn prepare_selected(app_version: &str, options: PrepareOptions<'_>) -> Result<String> {
    let layout = Layout::resolve()?;
    layout.ensure()?;
    let _lock = environment_lock(&layout)?;
    crate::activation_journal::recover(&layout, None)?;
    crate::progress::phase("checking");
    let current = if options.repair {
        inventory::load_current_for_repair(&layout)?
    } else {
        inventory::load_current(&layout)?
    };
    let (target, arch, platform) = platform();
    let restore_all = options.repair
        && current.as_ref().is_none_or(|value| {
            value.pc_version != app_version || value.target != target || value.arch != arch
        });
    let request = ResolveRequest {
        os_version: crate::system_compatibility::current_version().map_err(anyhow::Error::msg)?,
        schema_version: 1,
        installation_id: installation_id(&layout)?,
        client_version: app_version.to_string(),
        pc_version: app_version.to_string(),
        channel: "stable",
        runtime: "desktop",
        target: target.clone(),
        arch: arch.clone(),
        inventory: options.inventory(&layout, current.as_ref(), restore_all),
    };
    let client = FusionClient::new()?;
    let mut plan = client.resolve(&request)?;
    plan.actions.retain(|action| {
        !matches!(action.component_id.as_str(), "agent-reach" | "opencli")
    });
    if !options.initialize_defaults {
        crate::browser_selection::apply(
            &mut plan,
            &layout,
            current.as_ref(),
            options.repair_components,
        )?;
    }
    options.validate_driver(&plan)?;
    crate::progress::phase("planning");
    validate_plan(&plan, app_version, &target, &arch)?;
    crate::progress::plan(&plan.actions);
    let transaction = uuid::Uuid::new_v4().simple().to_string();
    let context = preparation::Context {
        layout: &layout,
        client: &client,
        transaction: &transaction,
        platform: &platform,
        current: current.as_ref(),
        inventory: &request.inventory,
        repair_components: options.repair_components.filter(|_| !restore_all),
    };
    context.prepare_and_publish(plan)
}

fn validate_action(action: &EnvironmentAction) -> Result<()> {
    crate::system_compatibility::require_component(&action.component_id, &action.version, &action.artifact.min_os_version).map_err(anyhow::Error::msg)?;
    crate::paths::safe_segment(&action.component_id, "component")?;
    crate::paths::safe_segment(&action.version, "version")?;
    if !matches!(action.action.as_str(), "keep" | "install" | "update") {
        bail!("unsupported environment action")
    }
    if !matches!(
        action.artifact.package_kind.as_str(),
        "binary"
            | "zip"
            | "tar_gz"
            | "tar_xz"
            | "npm_runtime_bundle_zip"
            | "npm_runtime_bundle_tar_gz"
            | "uvx_runtime_bundle_zip"
            | "uvx_runtime_bundle_tar_gz"
    ) {
        bail!("unsupported environment package kind")
    }
    if action
        .artifact
        .version_id
        .parse::<u64>()
        .unwrap_or_default()
        == 0
        || action
            .artifact
            .artifact_id
            .parse::<u64>()
            .unwrap_or_default()
            == 0
        || action.artifact.size_bytes == 0
        || action.artifact.sha256.len() != 64
        || action.artifact.sha256 != action.artifact.sha256.to_ascii_lowercase()
        || !action
            .artifact
            .sha256
            .bytes()
            .all(|value| value.is_ascii_hexdigit())
    {
        bail!("environment artifact integrity metadata is invalid")
    }
    Ok(())
}

fn validate_plan(
    plan: &crate::model::EnvironmentPlan,
    app_version: &str,
    target: &str,
    arch: &str,
) -> Result<()> {
    if plan.plan_id.parse::<u64>().unwrap_or_default() == 0
        || plan.catalog_revision == 0
        || plan.binding_revision == 0
        || plan.pc_version != app_version
        || plan.target != target
        || plan.arch != arch
    {
        bail!("Fusion environment plan does not match this installation")
    }
    Ok(())
}

pub fn commit(transaction: Option<&str>) -> Result<()> {
    let layout = Layout::resolve()?;
    layout.ensure()?;
    let _lock = environment_lock(&layout)?;
    let transaction = transaction.map(str::to_string).unwrap_or_else(|| {
        fs::read_to_string(layout.pending_transaction())
            .unwrap_or_default()
            .trim()
            .to_string()
    });
    if transaction.is_empty() {
        bail!("no prepared environment transaction is available")
    }
    crate::paths::safe_segment(&transaction, "transaction")?;
    let state = inventory::read_prepared(&layout, &transaction)?;
    crate::progress::committing(state.components.len());
    if state.transaction_id != transaction {
        bail!("prepared environment transaction identity does not match")
    }
    let snapshot = EnvironmentSnapshot {
        schema_version: 1,
        generation: state.transaction_id.clone(),
        pc_version: state.pc_version.clone(),
        catalog_revision: state.catalog_revision,
        binding_revision: state.binding_revision,
        target: state.target.clone(),
        arch: state.arch.clone(),
        created_at: Utc::now().to_rfc3339(),
        selected_components: Some(
            state
                .components
                .iter()
                .map(|value| value.component.component_id.clone())
                .collect(),
        ),
        components: state
            .components
            .iter()
            .map(|value| value.component.clone())
            .collect(),
    };
    for entry in &state.components {
        crate::system_compatibility::require_component(&entry.component.component_id, &entry.component.version, &entry.component.min_os_version).map_err(anyhow::Error::msg)?;
        crate::system_compatibility::require_git_profile(&entry.component.component_id, entry.component.entrypoints.contains_key(crate::system_compatibility::BASIC_GIT_ENTRYPOINT)).map_err(anyhow::Error::msg)?;
    }
    crate::maintenance::install(&layout, &state)?;
    activation::commit(&layout, &state, &snapshot)?;
    if let Err(error) = prepare_shared_python(&layout, &snapshot) {
        eprintln!("共享 Python 环境尚未就绪，Agent 可按需检查并修复：{error:#}");
    }
    if fs::read_to_string(layout.pending_transaction()).is_ok_and(|id| id.trim() == transaction) {
        let _ = fs::remove_file(layout.pending_transaction());
    }
    emit("environment", "committed", 0, 0);
    Ok(())
}

pub fn recover(transaction: Option<&str>) -> Result<()> {
    let layout = Layout::resolve()?;
    let _lock = environment_lock(&layout)?;
    crate::activation_journal::recover(&layout, transaction)
}

fn prepare_shared_python(layout: &Layout, snapshot: &EnvironmentSnapshot) -> Result<()> {
    if !crate::shared_python::supported() {
        return Ok(());
    }
    let uv = snapshot
        .components
        .iter()
        .find(|component| component.component_id == "uv")
        .and_then(|component| component.entrypoints.get("uv"))
        .context("共享 Python 初始化缺少受管 uv 入口")?;
    let uv = crate::paths::from_slash(&layout.root, uv)?;
    crate::shared_python::ensure(&layout.runtime, &uv, &|message| {
        eprintln!("{message}");
        crate::progress::event("uv", "verifying", 0, 0);
        println!(
            "{}",
            serde_json::json!({
                "componentId": "uv", "phase": "health_check", "message": message
            })
        );
        let _ = std::io::stdout().flush();
    })
    .map_err(anyhow::Error::msg)
}

pub fn diagnose() -> Result<u8> {
    let layout = Layout::resolve()?;
    let Some(snapshot) = inventory::load_current(&layout)? else {
        println!("{}", serde_json::json!({"status":"missing"}));
        return Ok(10);
    };
    let failures = snapshot
        .components
        .iter()
        .filter(|component| inventory::verify_component(&layout, component).is_err())
        .map(|component| component.component_id.clone())
        .collect::<Vec<_>>();
    let status = if failures.is_empty() {
        "healthy"
    } else {
        "corrupt"
    };
    println!(
        "{}",
        serde_json::json!({"status":status,"components":failures})
    );
    Ok(if failures.is_empty() { 0 } else { 10 })
}

fn environment_lock(layout: &Layout) -> Result<File> {
    let path = layout.runtime.join(".environment-writer.lock");
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&path)
        .with_context(|| format!("open environment writer lock: {}", path.display()))?;
    file.try_lock_exclusive().with_context(|| {
        format!(
            "lock environment writer (another operation may be running): {}",
            path.display()
        )
    })?;
    Ok(file)
}

fn installation_id(layout: &Layout) -> Result<String> {
    let path = layout.inventory.join("installation-id");
    if let Ok(value) = fs::read_to_string(&path) {
        let value = value.trim();
        if value.len() >= 8 && value.len() <= 128 {
            return Ok(value.to_string());
        }
    }
    let value = uuid::Uuid::new_v4().to_string();
    fs::write(&path, &value)
        .with_context(|| format!("write installation identity: {}", path.display()))?;
    Ok(value)
}
