use std::fs;
use std::io::Write;

use anyhow::{bail, Context, Result};
use chrono::Utc;

use super::environment_lock;
use crate::download::emit;
use crate::model::{EnvironmentSnapshot, PreparedState};
use crate::paths::{from_slash, Layout};
use crate::{activation, inventory};

pub fn commit(transaction: Option<&str>) -> Result<()> {
    let layout = Layout::resolve()?;
    layout.ensure()?;
    let _lock = environment_lock(&layout)?;
    commit_locked(layout, transaction)
}

pub(super) fn commit_locked(layout: Layout, transaction: Option<&str>) -> Result<()> {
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
    for entry in &state.components {
        crate::computer_driver::validate_record(&entry.component, entry.staged)?;
        crate::system_compatibility::require_component(
            &entry.component.component_id,
            &entry.component.version,
            &entry.component.min_os_version,
        )
        .map_err(anyhow::Error::msg)?;
        crate::system_compatibility::require_git_profile(
            &entry.component.component_id,
            entry
                .component
                .entrypoints
                .contains_key(crate::system_compatibility::BASIC_GIT_ENTRYPOINT),
        )
        .map_err(anyhow::Error::msg)?;
    }
    let snapshot = environment_snapshot(&state);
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

fn environment_snapshot(state: &PreparedState) -> EnvironmentSnapshot {
    let components: Vec<_> = state.components.iter().map(|e| e.component.clone()).collect();
    let selected = components.iter().map(|c| c.component_id.clone()).collect();
    EnvironmentSnapshot {
        schema_version: 1,
        generation: state.transaction_id.clone(),
        pc_version: state.pc_version.clone(),
        catalog_revision: state.catalog_revision,
        binding_revision: state.binding_revision,
        target: state.target.clone(),
        arch: state.arch.clone(),
        created_at: Utc::now().to_rfc3339(),
        selected_components: Some(selected),
        components,
    }
}

fn prepare_shared_python(layout: &Layout, snapshot: &EnvironmentSnapshot) -> Result<()> {
    if !crate::shared_python::supported() {
        return Ok(());
    }
    let component = snapshot
        .components
        .iter()
        .find(|component| component.component_id == "uv")
        .context("共享 Python 初始化缺少受管 uv 组件")?;
    let entry = component
        .entrypoints
        .get("uv")
        .context("共享 Python 初始化缺少受管 uv 入口")?;
    // 入口相对组件的版本目录，与库存校验和组件探测使用同一基准。
    let root = from_slash(&layout.root, &component.relative_path)?;
    let uv = from_slash(&root, entry)?;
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
