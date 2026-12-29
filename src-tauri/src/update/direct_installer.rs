#[cfg(feature = "tauri-runtime")]
use super::{desktop::Task, direct_payload};
use super::{direct_trust, download_policy, release, verify};
use std::{
    fs::File,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
};
#[cfg(feature = "tauri-runtime")]
use sha2::{Digest, Sha256};
#[cfg(feature = "tauri-runtime")]
use tauri::Manager;
#[cfg(feature = "tauri-runtime")]
use tauri_plugin_updater::Update;
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

pub struct Installer {
    pub path: PathBuf,
    // 保持禁止写入/删除的句柄，覆盖验签、能力检查和启动交接。
    _lock: File,
}

pub(super) fn open_verified(
    path: &Path,
    metadata: &release::DirectArtifact,
) -> Result<File, String> {
    let mut file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|e| e.to_string())?;
    verify::verify_file(&mut file, metadata)?;
    Ok(file)
}

fn seal(path: PathBuf, metadata: release::DirectArtifact) -> Result<Installer, String> {
    let file = open_verified(&path, &metadata)?;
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

#[cfg(feature = "tauri-runtime")]
fn cache_path(task: &Task, metadata: &release::DirectArtifact) -> Result<PathBuf, String> {
    let directory = task
        .app
        .path()
        .app_cache_dir()
        .map_err(|e| e.to_string())?
        .join("direct-installer");
    Ok(directory.join(format!("{}.exe", metadata.sha256.to_ascii_lowercase())))
}

#[cfg(feature = "tauri-runtime")]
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

#[cfg(feature = "tauri-runtime")]
async fn local(
    task: &Task,
    metadata: release::DirectArtifact,
) -> Result<Option<Installer>, String> {
    let path = cache_path(task, &metadata)?;
    tokio::task::spawn_blocking(move || {
        if let Some(installer) = installed(&metadata) {
            return Ok(Some(installer));
        }
        Ok(seal(path, metadata).ok())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(feature = "tauri-runtime")]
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
#[cfg(feature = "tauri-runtime")]
pub(super) async fn prepared(task: &Task, update: &Update) -> Result<Installer, String> {
    local(task, metadata(update)?)
        .await?
        .ok_or_else(|| "Prepared installer is missing or invalid; check for updates again".into())
}

#[cfg(feature = "tauri-runtime")]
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
    if bytes.len() as u64 != metadata.size
        || !format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(&metadata.sha256)
    {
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

#[cfg(feature = "server-runtime")]
pub(super) async fn prepare_verified(
    conn: &sea_orm::DatabaseConnection,
    (directory, metadata): (PathBuf, release::DirectArtifact),
    progress: impl FnMut(u64) + Send,
) -> Result<Installer, String> {
    let path = directory.join(format!("{}.exe", metadata.sha256.to_ascii_lowercase()));
    let remembered = metadata.clone();
    let cached = path.clone();
    let ready = tokio::task::spawn_blocking(move || {
        installed(&remembered).or_else(|| seal(cached, remembered).ok())
    })
    .await
    .map_err(|e| e.to_string())?;
    if let Some(installer) = ready {
        return Ok(installer);
    }
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|e| e.to_string())?;
    tokio::time::timeout(
        download_policy::TOTAL_TIMEOUT,
        super::native_download::download(conn, (&metadata, &path), progress),
    )
    .await
    .map_err(|_| "Installer download timed out")??;
    tokio::task::spawn_blocking(move || seal(path, metadata))
        .await
        .map_err(|e| e.to_string())?
}
