use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use super::{managed_path, ManagedComponent};
use crate::computer::driver;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedEnvironmentStatusReport {
    pub phase: String,
    pub components: Vec<ManagedComponentStatus>,
    pub offline: bool,
    pub writer_busy: bool,
    pub pending_activations: Vec<serde_json::Value>,
    pub manifest_generation: u64,
    pub digest: String,
    pub migrated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedComponentStatus {
    pub component_id: String,
    pub component_kind: String,
    pub version: String,
    pub installed: bool,
    pub active: bool,
    pub phase: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

pub fn init_status_report() -> ManagedEnvironmentStatusReport {
    let root = super::location::root();
    let raw = std::fs::read(root.join("inventory/environment-current.json")).unwrap_or_default();
    let parsed = super::snapshot::load(&root);
    let error = parsed.as_ref().err().cloned();
    let snapshot = parsed.ok();
    let mut components = snapshot
        .as_ref()
        .map(|value| {
            value
                .components
                .iter()
                .filter(|component| {
                    !matches!(
                        component.component_id.as_str(),
                        "officecli" | "agent-reach" | "opencli" | "environment-maintainer"
                    )
                })
                .map(|component| component_status(&root, component))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    components.push(builtin_agent_status());
    if let Some(component) = missing_computer_status(&components) {
        components.push(component);
    }
    if let Some(error) = error {
        components.push(unavailable_component("environment", "runtime", error));
    }
    let ready = components.iter().all(|item| item.active);
    ManagedEnvironmentStatusReport {
        phase: if ready { "ready" } else { "degraded" }.to_string(),
        components,
        offline: false,
        writer_busy: false,
        pending_activations: Vec::new(),
        manifest_generation: snapshot.map_or(0, |value| value.catalog_revision),
        digest: format!("{:x}", Sha256::digest(&raw)),
        migrated: false,
    }
}

fn missing_computer_status(
    components: &[ManagedComponentStatus],
) -> Option<ManagedComponentStatus> {
    if !crate::computer::bootstrap::runtime_supported()
        || components
            .iter()
            .any(|item| item.component_id == "cua-driver")
    {
        return None;
    }
    let mut component = unavailable_component(
        "cua-driver",
        "cli",
        "电脑操作组件尚未准备，请修复运行环境".into(),
    );
    component.version = crate::computer::driver::DRIVER_VERSION.into();
    Some(component)
}

fn unavailable_component(id: &str, kind: &str, error: String) -> ManagedComponentStatus {
    ManagedComponentStatus {
        component_id: id.into(),
        component_kind: kind.into(),
        version: String::new(),
        installed: false,
        active: false,
        phase: "degraded".into(),
        last_error: Some(error),
    }
}

fn builtin_agent_status() -> ManagedComponentStatus {
    let error = crate::internal_xinghe_worker::resolve_helper_path().err();
    let active = error.is_none();
    ManagedComponentStatus {
        component_id: "builtin-agent".into(),
        component_kind: "agent".into(),
        version: crate::internal_xinghe_worker::RUNTIME_VERSION.into(),
        installed: active,
        active,
        phase: if active { "ready" } else { "degraded" }.into(),
        last_error: error
            .map(|message| format!("内置 Agent 资源不完整，请重新运行应用安装包：{message}")),
    }
}

fn component_status(root: &Path, component: &ManagedComponent) -> ManagedComponentStatus {
    let error = component_error(root, component);
    let active = error.is_none();
    if let Some(error) = &error {
        tracing::warn!(component_id = %component.component_id, %error, "environment component unavailable after recheck");
    }
    ManagedComponentStatus {
        component_id: component.component_id.clone(),
        component_kind: component.component_kind.clone(),
        version: component.version.clone(),
        installed: active,
        active,
        phase: if active { "ready" } else { "degraded" }.to_string(),
        last_error: error,
    }
}

fn component_error(root: &Path, component: &ManagedComponent) -> Option<String> {
    const RECHECK_DELAY: std::time::Duration = std::time::Duration::from_millis(150);
    let check = || {
        crate::system_compatibility::require_component(&component.component_id, &component.version, &component.min_os_version)?;
        crate::system_compatibility::require_git_profile(&component.component_id, component.entrypoints.contains_key(crate::system_compatibility::BASIC_GIT_ENTRYPOINT))?;
        if component.files.is_empty() {
            return Err("组件安装记录为空".to_string());
        }
        for name in required_entrypoints(&component.component_id) {
            // 环境检查只判断现有文件是否完好。旧驱动由更新中心升级，不触发启动修复。
            verified_entrypoint(root, component, name)?;
        }
        Ok(())
    };
    // 与工具入口解析一致：短暂读锁或文件变化不能直接判定组件损坏。
    check().err()?;
    std::thread::sleep(RECHECK_DELAY);
    check().err()
}

pub(super) fn required_entrypoints(component: &str) -> &'static [&'static str] {
    match component {
        "node" => &["node", "npm", "npx"],
        "git" => &["git"],
        "uv" => &["uv", "uvx"],
        "chromix" => &["chromix"],
        "agent-browser" => &["agent-browser"],
        "officecli" => &["officecli"],
        "open-computer-use" => &["open-computer-use"],
        "cua-driver" => &["cua-driver"],
        _ => &[],
    }
}

pub(super) fn component_entrypoint(
    root: &Path,
    component: &ManagedComponent,
    name: &str,
) -> Result<PathBuf, String> {
    if component.component_id == driver::DRIVER_COMMAND && component.version != driver::DRIVER_VERSION
    {
        return Err("电脑操作驱动版本不匹配，请在更新中心检查系统组件".into());
    }
    verified_entrypoint(root, component, name)
}

fn verified_entrypoint(
    root: &Path,
    component: &ManagedComponent,
    name: &str,
) -> Result<PathBuf, String> {
    crate::system_compatibility::require_component(&component.component_id, &component.version, &component.min_os_version)?;
    crate::system_compatibility::require_git_profile(&component.component_id, component.entrypoints.contains_key(crate::system_compatibility::BASIC_GIT_ENTRYPOINT))?;
    let relative =
        if cfg!(windows) && component.component_id == "node" && matches!(name, "npm" | "npx") {
            let node = component
                .entrypoints
                .get("node")
                .ok_or("缺少 Node.js 入口记录")?;
            let directory = node.rsplit_once('/').map(|(directory, _)| directory);
            directory.map_or_else(|| format!("{name}.cmd"), |dir| format!("{dir}/{name}.cmd"))
        } else {
            component
                .entrypoints
                .get(name)
                .ok_or_else(|| format!("缺少组件入口记录：{name}"))?
                .clone()
        };
    let component_root = super::snapshot::component_path(root, &component.relative_path)
        .ok_or("组件目录缺失、不可读或不在受管目录内")?;
    let candidate = managed_path(&component_root, &relative).ok_or("组件入口路径无效")?;
    let record = component
        .files
        .iter()
        .find(|file| file.path == relative)
        .ok_or("组件入口缺少文件校验记录")?;
    if component.component_id == driver::DRIVER_COMMAND && component.version == driver::DRIVER_VERSION
    {
        let pin = driver::artifact_for_current_platform().ok_or("当前平台不支持电脑操作驱动")?;
        if component.artifact_sha256 != pin.archive_sha256
            || record.link_target.is_some()
            || record.sha256 != pin.executable_sha256
        {
            return Err("电脑操作驱动与应用固定摘要不匹配，请修复运行环境".into());
        }
    }
    super::verification::verify(&component_root, &candidate, record)
        .map_err(|error| format!("{name}：{error}"))?;
    Ok(candidate)
}
