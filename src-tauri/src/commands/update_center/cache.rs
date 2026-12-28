//! 仅缓存完整的已校验制品。安装时仍重新申请授权并验证内容，不保存票据或下载链接。
use crate::app_error::AppCommandError;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const RETENTION: Duration = Duration::from_secs(3 * 24 * 60 * 60);
const CAPACITY: u64 = 1024 * 1024 * 1024;
static PUBLISH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn root() -> PathBuf {
    crate::system_skills::data_dir_from_env()
        .join("cache")
        .join("update-center")
}

fn cache_file(digest: &str) -> Option<PathBuf> {
    (digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| root().join(digest.to_ascii_lowercase()))
}

fn io_error(error: std::io::Error) -> AppCommandError {
    AppCommandError::io_error("无法准备更新缓存").with_detail(error.to_string())
}

pub(crate) fn staging() -> Result<tempfile::TempDir, AppCommandError> {
    std::fs::create_dir_all(root()).map_err(io_error)?;
    tempfile::tempdir_in(root()).map_err(io_error)
}

pub(crate) async fn lookup(digest: &str, size: u64) -> Option<PathBuf> {
    let path = cache_file(digest)?;
    let info = tokio::fs::symlink_metadata(&path).await.ok()?;
    let age = info.modified().ok()?.elapsed().ok()?;
    (info.is_file() && info.len() == size && age < RETENTION).then_some(path)
}

pub(crate) async fn restore(digest: &str, archive: &Path, size: u64) {
    if let Some(file) = lookup(digest, size).await {
        if let Err(error) = tokio::fs::copy(file, archive).await {
            tracing::debug!(%error, "[update-center] cached artifact unavailable");
        }
    }
}

pub(crate) async fn publish(digest: &str, file: &Path) -> Result<(), AppCommandError> {
    let destination =
        cache_file(digest).ok_or_else(|| AppCommandError::invalid_input("缺少有效制品摘要"))?;
    let _guard = PUBLISH.lock().await;
    let size = tokio::fs::metadata(file).await.map_err(io_error)?.len();
    if size > CAPACITY {
        return Err(AppCommandError::invalid_input("更新包超出预下载缓存容量"));
    }
    let keep = destination.clone();
    tokio::task::spawn_blocking(move || prune(&keep, size))
        .await
        .map_err(|_| AppCommandError::io_error("更新缓存清理失败"))?
        .map_err(io_error)?;
    tokio::fs::rename(file, destination).await.map_err(io_error)
}

fn prune(keep: &Path, mut total: u64) -> std::io::Result<()> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(root())?.flatten() {
        if entry.path() == keep || cache_file(&entry.file_name().to_string_lossy()).is_none() {
            continue;
        }
        let meta = entry.metadata()?;
        if meta.is_file() {
            files.push((meta.modified()?, meta.len(), entry.path()));
        }
    }
    files.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for (date, size, path) in files {
        let expired = SystemTime::now().duration_since(date).unwrap_or_default() > RETENTION;
        if expired || total.saturating_add(size) > CAPACITY {
            std::fs::remove_file(path)?;
        } else {
            total += size;
        }
    }
    Ok(())
}
