use super::{desktop::Task, direct_payload, direct_trust, download_policy, release, verify};
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, os::windows::fs::OpenOptionsExt, path::PathBuf};
use tauri::Manager;
use tauri_plugin_updater::Update;
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

pub(super) struct Installer {
    pub path: PathBuf,
    // 保持禁止写入/删除的句柄，覆盖验签、能力检查和启动交接。
    _lock: File,
}

fn valid_bytes(bytes: &[u8], metadata: &release::DirectArtifact) -> bool {
    bytes.len() as u64 == metadata.size
        && format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(&metadata.sha256)
}

fn cached(path: &std::path::Path, metadata: &release::DirectArtifact) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    if file.metadata().ok()?.len() != metadata.size {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(metadata.size + 1).read_to_end(&mut bytes).ok()?;
    valid_bytes(&bytes, metadata).then_some(bytes)
}

fn seal(path: PathBuf, metadata: release::DirectArtifact) -> Result<Installer, String> {
    let mut file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&path)
        .map_err(|e| e.to_string())?;
    if file.metadata().map_err(|e| e.to_string())?.len() != metadata.size {
        return Err("Installer size changed".into());
    }
    let mut bytes = Vec::new();
    (&mut file)
        .take(metadata.size + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if !valid_bytes(&bytes, &metadata) {
        return Err("Installer digest changed".into());
    }
    verify::verify_release_signature(&bytes, &metadata.signature)?;
    direct_trust::verify(&path, &file)?;
    Ok(Installer { path, _lock: file })
}

fn installed_candidates(metadata: &release::DirectArtifact) -> Vec<PathBuf> {
    let Some(root) = std::env::current_exe()
        .ok()
        .and_then(|path| crate::desktop_bootstrap::resolve_install_root(&path))
    else {
        return Vec::new();
    };
    let directory = root.join("installer");
    vec![
        directory.join(format!(
            "原助理安装向导-{}.exe",
            metadata.sha256.to_ascii_lowercase()
        )),
        directory.join("原助理安装向导.exe"),
    ]
}

fn installed(metadata: &release::DirectArtifact) -> Option<Installer> {
    for path in installed_candidates(metadata) {
        if !path.is_file() {
            continue;
        }
        match seal(path, metadata.clone()) {
            Ok(installer) => {
                tracing::info!(
                    installer_sha256 = %metadata.sha256,
                    "[app-update] reusing the verified installed installer"
                );
                return Some(installer);
            }
            Err(error) => tracing::warn!(
                error = %error,
                "[app-update] installed installer is unusable; falling back to download"
            ),
        }
    }
    None
}

fn cache_path(task: &Task, metadata: &release::DirectArtifact) -> Result<PathBuf, String> {
    let directory = task
        .app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("direct-installer");
    Ok(directory.join(format!("{}.exe", metadata.sha256.to_ascii_lowercase())))
}

fn metadata(update: &Update) -> Result<release::DirectArtifact, String> {
    let ext = release::extensions(update).map_err(|e| e.to_string())?;
    let metadata = ext.bootstrapper.ok_or("Installer metadata is missing")?;
    direct_payload::validate(
        &metadata,
        ext.release_id.as_deref().unwrap_or(""),
        "bootstrapper",
    )?;
    let limit = download_policy::installer_limit(ext.max_artifact_bytes)?;
    download_policy::validate_size(metadata.size, limit)?;
    Ok(metadata)
}

async fn local(
    task: &Task,
    metadata: release::DirectArtifact,
) -> Result<Option<Installer>, String> {
    let path = cache_path(task, &metadata)?;
    tokio::task::spawn_blocking(move || {
        if let Some(installer) = installed(&metadata) {
            return Ok(Some(installer));
        }
        if cached(&path, &metadata).is_none() {
            return Ok(None);
        }
        seal(path, metadata).map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(super) async fn pending(
    task: &Task,
    update: &Update,
) -> Result<Option<release::DirectArtifact>, String> {
    if !direct_payload::uses_installer(update) {
        return Ok(None);
    }
    let metadata = metadata(update)?;
    Ok(local(task, metadata.clone())
        .await?
        .is_none()
        .then_some(metadata))
}

// 交接只使用已验签的本地文件。文件变动时留在主程序里重试，不能在退出阶段重新下载。
pub(super) async fn prepared(task: &Task, update: &Update) -> Result<Installer, String> {
    local(task, metadata(update)?)
        .await?
        .ok_or_else(|| "Prepared installer is missing or invalid; check for updates again".into())
}

pub(super) async fn prepare(
    task: &Task,
    transfer: &super::download_transport::Transfer<'_>,
    pending: Option<release::DirectArtifact>,
) -> Result<(), String> {
    let Some(metadata) = pending else {
        return Ok(());
    };
    let path = cache_path(task, &metadata)?;
    let directory = path.parent().ok_or("Invalid installer cache")?;
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|e| e.to_string())?;
    let bytes = super::range_download::download(transfer, &metadata.url, metadata.size).await?;
    if !valid_bytes(&bytes, &metadata) {
        return Err("Installer digest mismatch".into());
    }
    verify::verify_release_signature(&bytes, &metadata.signature)?;
    let temp = tempfile::NamedTempFile::new_in(directory).map_err(|e| e.to_string())?;
    tokio::fs::write(temp.path(), &bytes)
        .await
        .map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist(&path).map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || seal(path, metadata))
        .await
        .map_err(|e| e.to_string())??;
    Ok(())
}
