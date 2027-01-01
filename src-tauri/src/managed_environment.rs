use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

mod file_stamp;
mod location;
mod repair;
pub(crate) mod updates;
mod snapshot;
mod status;
mod verification;
mod verification_cache;
mod verification_store;

static WRITER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub use repair::{change_computer_driver, repair_startup, repair_with_progress, RepairRequest};
pub use status::{init_status_report, ManagedEnvironmentStatusReport};

pub async fn lock_writer() -> tokio::sync::MutexGuard<'static, ()> {
    WRITER.lock().await
}

pub fn components_need_repair(report: &ManagedEnvironmentStatusReport) -> bool {
    if crate::distribution_platform::TARGET == "windows7" {
        return false;
    }
    #[cfg(feature = "tauri-runtime")]
    let browser_enabled = crate::preferences::load().full_browser_enabled;
    #[cfg(not(feature = "tauri-runtime"))]
    let browser_enabled = false;
    core_components_need_repair(report)
        // 清单中包含已选装的可选组件；内置 Agent 只能通过应用安装包修复。
        || report.components.iter().any(|component| {
            !component.active
                && component.component_id != "builtin-agent"
                && (browser_enabled
                    || !matches!(component.component_id.as_str(), "chromix" | "agent-browser"))
        })
}

fn core_components_need_repair(report: &ManagedEnvironmentStatusReport) -> bool {
    if crate::distribution_platform::TARGET == "windows7" {
        return false;
    }
    ["node", "git", "uv"].iter().any(|component_id| {
        report
            .components
            .iter()
            .find(|component| component.component_id == *component_id)
            .map_or(true, |component| !component.active)
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    schema_version: u8,
    generation: String,
    pc_version: String,
    target: String,
    arch: String,
    catalog_revision: u64,
    #[serde(default)]
    selected_components: Option<Vec<String>>,
    components: Vec<ManagedComponent>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManagedComponent {
    #[serde(default)]
    min_os_version: String,
    #[serde(default)]
    artifact_sha256: String,
    component_id: String,
    component_kind: String,
    version: String,
    relative_path: String,
    entrypoints: std::collections::BTreeMap<String, String>,
    files: Vec<ManagedFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManagedFile {
    path: String,
    size: u64,
    sha256: String,
    link_target: Option<String>,
}

pub fn entrypoint(component: &str, name: &str) -> Option<PathBuf> {
    const RETRIES: usize = 3;
    let root = location::root();
    for attempt in 0..RETRIES {
        if let Some(path) = entrypoint_once(&root, component, name) {
            return Some(path);
        }
        if attempt + 1 < RETRIES {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    None
}

fn entrypoint_once(root: &Path, component_id: &str, name: &str) -> Option<PathBuf> {
    let snapshot = snapshot::load(root).ok()?;
    let component = snapshot
        .components
        .iter()
        .find(|item| item.component_id == component_id)?;
    status::component_entrypoint(root, component, name).ok()
}

pub fn component_root(component: &str) -> Option<PathBuf> {
    let root = location::root();
    let snapshot = snapshot::load(&root).ok()?;
    let component = snapshot
        .components
        .iter()
        .find(|item| item.component_id == component)?;
    let path = snapshot::component_path(&root, &component.relative_path)?;
    crate::system_compatibility::require_macos(&component.min_os_version).ok()?;
    path.is_dir().then_some(path)
}

pub fn component_version(component: &str) -> Option<String> {
    let root = location::root();
    let snapshot = snapshot::load(&root).ok()?;
    snapshot
        .components
        .iter()
        .find(|item| item.component_id == component)
        .map(|item| item.version.clone())
}

pub fn tool_entrypoint(name: &str) -> Option<PathBuf> {
    match name {
        "node" | "npm" | "npx" => entrypoint("node", name),
        "git" => entrypoint("git", "git"),
        "uv" | "uvx" => entrypoint("uv", name),
        "officecli" => crate::office_embedded::agent_entrypoint().ok(),
        "open-computer-use" => entrypoint("open-computer-use", "open-computer-use"),
        "cua-driver" => entrypoint("cua-driver", "cua-driver"),
        _ => None,
    }
}

pub(crate) fn require_tool_entrypoint(name: &str) -> Result<PathBuf, String> {
    if name == "officecli" {
        return crate::office_embedded::agent_entrypoint();
    }
    let root = location::root();
    let snapshot = snapshot::load(&root)?;
    let component = snapshot
        .components
        .iter()
        .find(|item| item.component_id == name)
        .ok_or_else(|| format!("缺少受管 {name} 运行时，请在设置中修复运行环境"))?;
    status::component_entrypoint(&root, component, name)
}

// 运行环境事务由安装向导承担：显式覆盖优先，其次是安装时登记的常驻向导，最后是随包向导。
fn environment_wizard() -> Option<PathBuf> {
    let mut candidates = std::env::var_os("IYW_CLAW_INSTALLER_PATH")
        .map(PathBuf::from)
        .into_iter()
        .collect::<Vec<_>>();
    candidates.extend(recorded_wizard());
    candidates.extend(bundled_wizard());
    candidates.into_iter().find(|path| path.is_file())
}

// 环境提交时由向导写入 maintenance/repair.json；路径与品牌化安装器文件名无关。
fn recorded_wizard() -> Option<PathBuf> {
    let raw = std::fs::read_to_string(location::root().join("maintenance/repair.json")).ok()?;
    let installer = serde_json::from_str::<serde_json::Value>(&raw)
        .ok()?
        .get("installer")?
        .as_str()?
        .to_owned();
    (!installer.is_empty()).then(|| PathBuf::from(installer))
}

// 随包向导覆盖没有常驻向导的首次启动：DMG 拖拽安装与直接运行 AppImage。
// 品牌安装的用户目录与默认品牌不同，由各自的常驻向导负责，不能回退到默认品牌的向导。
fn bundled_wizard() -> Option<PathBuf> {
    #[cfg(all(feature = "tauri-runtime", any(target_os = "macos", target_os = "linux")))]
    {
        if crate::brand::id() != "iyw" {
            return None;
        }
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).ok()?;
        let package = tauri::PackageInfo {
            name: config["productName"].as_str()?.to_owned(),
            version: env!("CARGO_PKG_VERSION").parse().ok()?,
            authors: env!("CARGO_PKG_AUTHORS"),
            description: env!("CARGO_PKG_DESCRIPTION"),
            crate_name: env!("CARGO_PKG_NAME"),
        };
        let root = tauri::utils::platform::resource_dir(&package, &Default::default())
            .ok()?
            .join("wizard");
        let raw = std::fs::read_to_string(root.join("wizard.json")).ok()?;
        let executable = serde_json::from_str::<serde_json::Value>(&raw)
            .ok()?
            .get("executable")?
            .as_str()?
            .to_owned();
        managed_path(&root, &executable).filter(|path| path.is_file())
    }
    #[cfg(not(all(feature = "tauri-runtime", any(target_os = "macos", target_os = "linux"))))]
    {
        None
    }
}

fn managed_path(root: &Path, relative: &str) -> Option<PathBuf> {
    if relative.is_empty()
        || relative.split('/').any(|part| {
            matches!(part, "" | "." | "..")
                || part.contains(['\\', ':', '\0'])
                || part.ends_with([' ', '.'])
        })
    {
        return None;
    }
    let path = relative
        .split('/')
        .fold(root.to_path_buf(), |path, part| path.join(part));
    path.components()
        .all(|part| {
            matches!(
                part,
                Component::Prefix(_) | Component::RootDir | Component::Normal(_)
            )
        })
        .then_some(path)
}
