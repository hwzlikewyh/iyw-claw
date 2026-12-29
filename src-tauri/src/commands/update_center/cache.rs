//! 仅缓存完整的已校验制品。安装时仍重新申请授权并验证内容，不保存票据或下载链接。
use crate::app_error::AppCommandError;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Weak};
use tokio::sync::{Mutex, OwnedMutexGuard};

pub(crate) const CAPACITY: u64 = 1024 * 1024 * 1024;
static PUBLISH: Mutex<()> = Mutex::const_new(());
type Transfers = HashMap<String, Weak<Mutex<()>>>;
static TRANSFERS: LazyLock<Mutex<Transfers>> = LazyLock::new(|| Mutex::new(HashMap::new()));

// 后台预下载和手动安装只在处理同一摘要时互相等待。取得锁后重新查缓存。
pub(crate) async fn claim(digest: &str) -> OwnedMutexGuard<()> {
    let transfer = {
        let mut active = TRANSFERS.lock().await;
        active.retain(|_, value| value.strong_count() > 0);
        let slot = active.entry(digest.to_ascii_lowercase()).or_default();
        let lock = slot.upgrade().unwrap_or_else(|| Arc::new(Mutex::new(())));
        *slot = Arc::downgrade(&lock);
        lock
    };
    transfer.lock_owned().await
}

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
    (info.is_file() && size > 0 && info.len() == size).then_some(path)
}

pub(crate) async fn restore(digest: &str, archive: &Path, size: u64) -> bool {
    let Some(file) = lookup(digest, size).await else {
        return false;
    };
    let Some(parent) = archive.parent() else {
        return false;
    };
    let result = async {
        tokio::fs::create_dir_all(parent).await?;
        let temp = tempfile::NamedTempFile::new_in(parent)?;
        tokio::fs::copy(file, temp.path()).await?;
        temp.persist(archive).map_err(|error| error.error)?;
        Ok::<_, std::io::Error>(())
    }
    .await;
    if let Err(error) = result {
        tracing::debug!(kind=?error.kind(), "[update-center] cached artifact unavailable");
        return false;
    }
    true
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
        let meta = std::fs::symlink_metadata(entry.path())?;
        if meta.is_file() {
            files.push((meta.modified()?, meta.len(), entry.path()));
        }
    }
    files.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for (_, size, path) in files {
        if total.saturating_add(size) > CAPACITY {
            // 仅在实际回收时和认领下载互斥，防止并发保存驱逐另一路正在复用的文件。
            let active = TRANSFERS.blocking_lock();
            let digest = path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or_default();
            if active
                .get(digest)
                .is_some_and(|lock| lock.strong_count() > 0)
            {
                total = total.saturating_add(size);
                continue;
            }
            std::fs::remove_file(path)?;
        } else {
            total += size;
        }
    }
    Ok(())
}
