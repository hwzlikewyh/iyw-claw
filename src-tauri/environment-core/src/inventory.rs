use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

use anyhow::{bail, Context, Result};
use walkdir::WalkDir;

use crate::download::hash_file;
use crate::model::{
    EnvironmentSnapshot, FileRecord, InstalledComponent, InventoryEntry, PreparedState,
};
use crate::paths::{from_slash, slash_relative, Layout};

#[path = "inventory_cache.rs"]
mod cache;
#[path = "inventory_check.rs"]
mod check;

pub use check::selected_installation_inventory;

pub fn load_current(layout: &Layout) -> Result<Option<EnvironmentSnapshot>> {
    read_json_optional(&layout.current_snapshot())
}

pub fn load_current_for_repair(layout: &Layout) -> Result<Option<EnvironmentSnapshot>> {
    let path = layout.current_snapshot();
    match read_json_optional(&path) {
        Err(error) if error.downcast_ref::<serde_json::Error>().is_some() => {
            let backup = layout
                .quarantine
                .join(format!("environment-current-{}.json", uuid::Uuid::new_v4()));
            crate::retry::file("quarantine invalid environment inventory", &backup, || {
                fs::rename(&path, &backup)
            })
            .with_context(|| {
                format!(
                    "quarantine invalid environment inventory: {}; backup: {}",
                    path.display(),
                    backup.display()
                )
            })?;
            eprintln!(
                "invalid environment inventory quarantined: path={}; backup={}; error={error:#}",
                path.display(),
                backup.display()
            );
            Ok(None)
        }
        result => result,
    }
}

pub fn current_pc_version() -> Option<String> {
    let layout = Layout::resolve().ok()?;
    load_current(&layout)
        .ok()
        .flatten()
        .map(|value| value.pc_version)
}

pub fn installation_inventory(
    layout: &Layout,
    snapshot: Option<&EnvironmentSnapshot>,
    full_check: bool,
) -> Vec<InventoryEntry> {
    let (target, arch, _) = crate::paths::platform();
    snapshot
        .into_iter()
        .filter(|value| value.target == target && value.arch == arch)
        .flat_map(|value| &value.components)
        .map(|component| {
            crate::download::emit(&component.component_id, "checking", 0, 0);
            inventory_entry(layout, component, full_check)
        })
        .collect()
}

pub fn verify_component(layout: &Layout, component: &InstalledComponent) -> Result<()> {
    check_component(layout, component, true)
}

pub fn check_component(
    layout: &Layout,
    component: &InstalledComponent,
    full_check: bool,
) -> Result<()> {
    crate::system_compatibility::require_component(&component.component_id, &component.version, &component.min_os_version).map_err(anyhow::Error::msg)?;
    crate::system_compatibility::require_git_profile(&component.component_id, component.entrypoints.contains_key(crate::system_compatibility::BASIC_GIT_ENTRYPOINT)).map_err(anyhow::Error::msg)?;
    let started = std::time::Instant::now();
    let mode = if full_check { "full" } else { "quick" };
    let result = check::component(layout, component, full_check);
    match &result {
        Ok(()) => eprintln!(
            "environment component check: component={}; mode={mode}; result=ok; elapsed_ms={}",
            component.component_id, started.elapsed().as_millis()
        ),
        Err(error) => eprintln!(
            "environment component check: component={}; mode={mode}; result=failed; elapsed_ms={}; error={error:#}",
            component.component_id, started.elapsed().as_millis()
        ),
    }
    result
}

fn inventory_entry(
    layout: &Layout,
    component: &InstalledComponent,
    full_check: bool,
) -> InventoryEntry {
    // 普通安装仅检查必要入口，修复先完整校验以选择损坏组件。
    let healthy = check_component(layout, component, full_check).is_ok();
    InventoryEntry {
        component_key: component.component_id.clone(),
        component_kind: component.component_kind.clone(),
        current_version: component.version.clone(),
        sha256: component.artifact_sha256.clone(),
        active: true,
        pinned: false,
        healthy,
        lkg: true,
    }
}

pub fn describe_component(
    layout: &Layout,
    component_id: &str,
    root: &Path,
) -> Result<(Vec<FileRecord>, BTreeMap<String, String>)> {
    let records = file_records(root)?;
    let files = cache::immutable_records(component_id, &records)
        .cloned()
        .collect();
    let entrypoints = discover_entrypoints(component_id, root)?;
    validate_entrypoints(component_id, &entrypoints)?;
    for entrypoint in entrypoints.values() {
        let path = from_slash(root, entrypoint)?;
        if !path.is_file() {
            bail!("component entrypoint is missing")
        }
    }
    let _ = slash_relative(&layout.root, root)?;
    Ok((files, entrypoints))
}

fn file_records(root: &Path) -> Result<Vec<FileRecord>> {
    let mut records = Vec::new();
    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry.context("walk staged component")?;
        if entry.file_type().is_symlink() {
            records.push(FileRecord {
                path: slash_relative(root, entry.path())?,
                size: 0,
                sha256: String::new(),
                link_target: Some(
                    fs::read_link(entry.path())?
                        .to_string_lossy()
                        .replace('\\', "/"),
                ),
            });
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        records.push(FileRecord {
            path: slash_relative(root, path)?,
            size: entry.metadata()?.len(),
            sha256: hash_file(path)?,
            link_target: None,
        });
    }
    records.sort_by(|left, right| left.path.cmp(&right.path));
    if records.is_empty() {
        bail!("staged component contains no files")
    }
    Ok(records)
}

fn discover_entrypoints(component: &str, root: &Path) -> Result<BTreeMap<String, String>> {
    let mut values = BTreeMap::new();
    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry?;
        // macOS Node 发行包中的 npm/npx 是指向包内脚本的符号链接。
        if !entry.file_type().is_file()
            && !(cfg!(target_os = "macos")
                && entry.file_type().is_symlink()
                && entry.path().is_file())
        {
            continue;
        }
        let relative = slash_relative(root, entry.path())?;
        let lower = relative.to_ascii_lowercase();
        add_entrypoint(component, &lower, &relative, &mut values);
    }
    Ok(values)
}

fn add_entrypoint(
    component: &str,
    lower: &str,
    relative: &str,
    values: &mut BTreeMap<String, String>,
) {
    let file = lower.rsplit('/').next().unwrap_or(lower);
    let name = match component {
        "node" if file == if cfg!(windows) { "node.exe" } else { "node" } => Some("node"),
        "node" if file == if cfg!(windows) { "npm.cmd" } else { "npm" } => Some("npm"),
        "node" if file == if cfg!(windows) { "npx.cmd" } else { "npx" } => Some("npx"),
        "git" if lower.ends_with("cmd/git.exe") || lower.ends_with("bin/git") => Some("git"),
        "uv" if matches!(file, "uv" | "uv.exe") => Some("uv"),
        "uv" if matches!(file, "uvx" | "uvx.exe") => Some("uvx"),
        "chromix" if matches!(file, "chrome" | "chrome.exe" | "chromium") => Some("chromix"),
        "agent-browser" if file.contains("agent-browser") => Some("agent-browser"),
        "officecli" if file.contains("officecli") => Some("officecli"),
        "agent-reach"
            if lower.ends_with("bin/agent-reach") || lower.ends_with("bin/agent-reach.cmd") =>
        {
            Some("agent-reach")
        }
        "open-computer-use" if is_open_computer_use_entrypoint(lower) => Some("open-computer-use"),
        "cua-driver" if matches!(file, "cua-driver" | "cua-driver.exe") => Some("cua-driver"),
        _ => None,
    };
    if let Some(name) = name {
        values
            .entry(name.to_string())
            .and_modify(|current| {
                if component == "node"
                    && relative.matches('/').count() < current.matches('/').count()
                {
                    *current = relative.to_string();
                }
            })
            .or_insert_with(|| relative.to_string());
    }
}

fn is_open_computer_use_entrypoint(path: &str) -> bool {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "aarch64") => path.ends_with("dist/windows/arm64/open-computer-use.exe"),
        ("windows", "x86_64") => path.ends_with("dist/windows/amd64/open-computer-use.exe"),
        // No verified 32-bit open-computer-use artifact is currently published.
        ("windows", "x86") => false,
        ("linux", "aarch64") => path.ends_with("dist/linux/arm64/open-computer-use"),
        ("linux", _) => path.ends_with("dist/linux/amd64/open-computer-use"),
        ("macos", _) => path.ends_with("open computer use.app/contents/macos/opencomputeruse"),
        _ => false,
    }
}

fn validate_entrypoints(component: &str, values: &BTreeMap<String, String>) -> Result<()> {
    let required: &[&str] = match component {
        "node" => &["node", "npm", "npx"],
        "git" => &["git"],
        "uv" => &["uv", "uvx"],
        "chromix" => &["chromix"],
        "agent-browser" => &["agent-browser"],
        "officecli" => &["officecli"],
        "agent-reach" => &["agent-reach"],
        "open-computer-use" => &["open-computer-use"],
        "cua-driver" => &["cua-driver"],
        _ => &[],
    };
    if required.iter().all(|name| values.contains_key(*name)) {
        return Ok(());
    }
    bail!("component {component} is missing a required entrypoint")
}

pub fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<()> {
    let parent = path.parent().context("JSON path has no parent")?;
    crate::retry::file("create inventory directory", parent, || {
        fs::create_dir_all(parent)
    })?;
    let temporary = path.with_extension(format!("tmp-{}", uuid::Uuid::new_v4().simple()));
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(&serde_json::to_vec_pretty(value)?)?;
        file.sync_all()
    })()
    .with_context(|| format!("write inventory: {}", temporary.display()))
    .and_then(|_| crate::retry::file("publish inventory", path, || replace_file(&temporary, path)));
    if result.is_err() && temporary.exists() {
        if let Err(error) = fs::remove_file(&temporary) {
            eprintln!(
                "inventory temporary cleanup failed: {}; error={error}",
                temporary.display()
            );
        }
    }
    result
}

pub fn read_prepared(layout: &Layout, transaction: &str) -> Result<PreparedState> {
    let path = layout.transaction_dir(transaction)?.join("prepared.json");
    let bytes = fs::read(&path)
        .with_context(|| format!("read prepared transaction: {}", path.display()))?;
    serde_json::from_slice(&bytes).context("decode prepared environment transaction")
}

fn read_json_optional<T: serde::de::DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .context("decode environment inventory"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("read inventory: {}", path.display())),
    }
}

#[cfg(not(windows))]
fn replace_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    fs::rename(source, destination)
}

#[cfg(windows)]
fn replace_file(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let source = source
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let destination = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let flags = MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH;
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), flags) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
