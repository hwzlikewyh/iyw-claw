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

fn environment_helper() -> Option<PathBuf> {
    let file = format!("iyw-environment{}", std::env::consts::EXE_SUFFIX);
    let mut candidates = std::env::var_os("IYW_CLAW_ENVIRONMENT_HELPER_PATH")
        .map(PathBuf::from)
        .into_iter()
        .collect::<Vec<_>>();
    if let Ok(executable) = std::env::current_exe() {
        if let Some(directory) = executable.parent() {
            candidates.push(directory.join(&file));
        }
    }
    if cfg!(debug_assertions) {
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "binaries/iyw-environment-{}{}",
            env!("IYW_CLAW_TARGET_TRIPLE"),
            std::env::consts::EXE_SUFFIX
        )));
    }
    candidates.into_iter().find(|path| path.is_file())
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
