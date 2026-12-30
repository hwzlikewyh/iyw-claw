//! 以发布清单的内容摘要复用完整包，主程序与向导共用目录，每次使用都校验当前签名。
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tauri::Manager;
use tauri_plugin_updater::Update;
use tokio::io::AsyncWriteExt;

use super::{download_policy, release, verify};

const CACHE_CAPACITY: u64 = download_policy::HARD_MAX_BYTES;

fn legacy_key(update: &Update, ext: &release::ReleaseExtensions) -> Result<String, String> {
    let identity = serde_json::to_vec(&(
        &update.version,
        &update.target,
        &update.signature,
        crate::brand::PRODUCT,
        &ext.release_id,
    ))
    .map_err(|error| error.to_string())?;
    Ok(format!("{:x}", Sha256::digest(identity)))
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) fn cache_path(app: &tauri::AppHandle, update: &Update) -> Result<PathBuf, String> {
    let ext = release::extensions(update).map_err(|error| error.to_string())?;
    let key = match ext.sha256.as_deref().map(str::trim) {
        Some(value) if valid_digest(value) => value.to_ascii_lowercase(),
        Some(_) => return Err("Invalid update download checksum".into()),
        None => legacy_key(update, &ext)?,
    };
    Ok(app
        .path()
        .app_cache_dir()
        .map_err(|error| error.to_string())?
        .join("app-updates")
        .join(format!("{key}.package")))
}

fn packages(directory: &Path) -> impl Iterator<Item = (PathBuf, std::fs::Metadata)> {
    std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension()? != "package" || !valid_digest(path.file_stem()?.to_str()?) {
                return None;
            }
            let meta = std::fs::symlink_metadata(&path).ok()?;
            meta.is_file().then_some((path, meta))
        })
}

// 不按天数淘汰仍然可用的文件。只在写入后按容量回收本模块的旧包。
fn prune(keep: &Path, mut total: u64) {
    let Some(directory) = keep.parent() else {
        return;
    };
    let mut files: Vec<_> = packages(directory)
        .filter(|(path, _)| path != keep)
        .collect();
    files.sort_by_key(|(_, meta)| std::cmp::Reverse(meta.modified().ok()));
    for (path, meta) in files {
        if total.saturating_add(meta.len()) <= CACHE_CAPACITY {
            total += meta.len();
        } else if let Err(error) = std::fs::remove_file(path) {
            tracing::debug!(%error, "[app-update] could not reclaim an old package");
        }
    }
}

// 应用包继续按容量回收。这里只清理下载目录中已被替代的安装向导。
pub(super) fn prune_superseded(app: &tauri::AppHandle) {
    let Ok(root) = app.path().app_cache_dir() else {
        return;
    };
    tauri::async_runtime::spawn_blocking(move || {
        let installers = root.join("direct-installer");
        if plain_dir(&root) && plain_dir(&installers) {
            prune_installers(&installers);
        }
    });
}

fn plain_dir(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & REPARSE_POINT != 0 {
            return false;
        }
    }
    meta.is_dir() && !meta.is_symlink()
}

fn prune_installers(dir: &Path) {
    const KEEP: usize = 2;
    const RETENTION: std::time::Duration = std::time::Duration::from_secs(30 * 24 * 60 * 60);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "exe")
            || !path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(valid_digest)
        {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if let Ok(at) = meta.modified() {
            files.push((at, path));
        }
    }
    files.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    for (at, path) in files.into_iter().skip(KEEP) {
        if !at.elapsed().is_ok_and(|age| age > RETENTION) {
            continue;
        }
        if let Err(error) = std::fs::remove_file(path) {
            tracing::warn!(%error, "[app-update] expired installer retained");
        }
    }
}

fn matches_content(bytes: &[u8], ext: &release::ReleaseExtensions) -> bool {
    if ext.size.is_some_and(|size| size != bytes.len() as u64) {
        return false;
    }
    match ext.sha256.as_deref() {
        Some(expected) => {
            format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(expected.trim())
        }
        None => true,
    }
}

fn read_candidate(path: &Path, ext: &release::ReleaseExtensions, limit: u64) -> Option<Vec<u8>> {
    let info = std::fs::symlink_metadata(path).ok()?;
    if !info.is_file() || ext.size.is_some_and(|size| size != info.len()) {
        return None;
    }
    download_policy::validate_size(info.len(), limit).ok()?;
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::with_capacity(info.len() as usize);
    file.take(info.len() + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 == info.len() && matches_content(&bytes, ext)).then_some(bytes)
}

fn load_verified(path: &Path, update: &Update) -> Result<Option<Vec<u8>>, String> {
    let ext = release::extensions(update).map_err(|error| error.to_string())?;
    download_policy::validate_release(&ext)?;
    let limit = download_policy::artifact_limit(ext.max_artifact_bytes)?;
    let directory = path.parent().ok_or("Invalid update cache directory")?;
    let mut candidates = vec![path.to_owned()];
    if ext.sha256.is_some() {
        let legacy = directory.join(format!("{}.package", legacy_key(update, &ext)?));
        candidates.push(legacy.clone());
        // 旧包也可能来自另一条发布记录，按大小筛选后核对内容。
        candidates.extend(packages(directory).filter_map(|(file, meta)| {
            (file != path && file != legacy && Some(meta.len()) == ext.size).then_some(file)
        }));
    }
    for file in candidates {
        let Some(bytes) = read_candidate(&file, &ext, limit) else {
            continue;
        };
        if let Err(error) = verify::verify_release_signature(&bytes, &update.signature) {
            if ext.sha256.is_some() {
                return Err(error);
            }
            continue;
        }
        if file != path {
            if let Err(error) = std::fs::rename(&file, path) {
                // 旧包可能仍被另一窗口读取，保留来源并从已经验签的字节原子落盘。
                tracing::debug!(kind=?error.kind(), "[app-update] copying verified legacy cache");
                persist_verified(directory, path, &bytes)
                    .map_err(|e| format!("Failed to migrate update cache: {e}"))?;
            }
            prune(path, bytes.len() as u64);
        }
        tracing::info!(version = %update.version, "[app-update] reusing verified download cache");
        return Ok(Some(bytes));
    }
    Ok(None)
}

pub async fn load(app: &tauri::AppHandle, update: &Update) -> Result<Option<Vec<u8>>, String> {
    let path = cache_path(app, update)?;
    let update = update.clone();
    tokio::task::spawn_blocking(move || load_verified(&path, &update))
        .await
        .map_err(|error| error.to_string())?
}

pub async fn store(app: &tauri::AppHandle, update: &Update, bytes: &[u8]) -> Result<(), String> {
    let path = cache_path(app, update)?;
    let ext = release::extensions(update).map_err(|error| error.to_string())?;
    download_policy::validate_release(&ext)?;
    let size = bytes.len() as u64;
    download_policy::validate_size(
        size,
        download_policy::artifact_limit(ext.max_artifact_bytes)?,
    )?;
    if !matches_content(bytes, &ext) {
        return Err("Update download size or checksum does not match the release".into());
    }
    verify::verify_release_signature(bytes, &update.signature)?;
    let directory = path.parent().ok_or("Invalid update cache directory")?;
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| format!("Failed to create update download cache: {error}"))?;
    persist(directory, &path, bytes)
        .await
        .map_err(|error| format!("Failed to save update download cache: {error}"))?;
    if let Err(error) = tokio::task::spawn_blocking(move || prune(&path, size)).await {
        tracing::warn!(%error, "[app-update] cache cleanup unavailable");
    }
    tracing::info!(version = %update.version, size, "[app-update] saved verified download cache");
    Ok(())
}

fn persist_verified(directory: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

async fn persist(directory: &Path, path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let temporary = tempfile::NamedTempFile::new_in(directory)?;
    let mut file = tokio::fs::File::from_std(temporary.reopen()?);
    file.write_all(bytes).await?;
    file.sync_all().await?;
    drop(file);
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}
