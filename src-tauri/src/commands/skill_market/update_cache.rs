use super::types::SkillInstallPlan;
use crate::app_error::AppCommandError;
use crate::commands::update_center::cache;
use sea_orm::DatabaseConnection;
use tokio::io::AsyncReadExt;

pub(super) async fn read(digest: &str, size: u64) -> Option<Vec<u8>> {
    let path = cache::lookup(digest, size).await?;
    let file = tokio::fs::File::open(path).await.ok()?;
    let mut bytes = Vec::new();
    file.take(size.checked_add(1)?)
        .read_to_end(&mut bytes)
        .await
        .ok()?;
    (bytes.len() as u64 == size
        && crate::acp::skill_package::hash_bytes(&bytes).eq_ignore_ascii_case(digest))
    .then_some(bytes)
}

pub(super) async fn save(digest: &str, bytes: &[u8]) -> Result<(), AppCommandError> {
    let staging = cache::staging()?;
    let path = staging.path().join("package");
    tokio::fs::write(&path, bytes)
        .await
        .map_err(|_| AppCommandError::io_error("无法写入更新缓存"))?;
    cache::publish(digest, &path).await
}

pub(super) async fn prepare(
    conn: &DatabaseConnection,
    plan: &SkillInstallPlan,
) -> Result<(), AppCommandError> {
    let total = plan.items.iter().try_fold(0u64, |total, item| {
        total.checked_add(item.download.artifact_size)
    });
    if total.is_none_or(|size| size > cache::CAPACITY) {
        return Err(AppCommandError::invalid_input("此版本仅支持安装时下载"));
    }
    for item in &plan.items {
        let digest = &item.download.object_sha256;
        let size = item.download.artifact_size;
        if digest.is_empty() || size == 0 {
            return Err(AppCommandError::invalid_input("此版本仅支持安装时下载"));
        }
        if let Some(bytes) = read(digest, size).await {
            super::install::validate_downloaded_package(&bytes, item)?;
            continue;
        }
        let bytes = super::download_ticket::download_package(conn, item, |_, _| {}).await?;
        super::install::validate_downloaded_package(&bytes, item)?;
        drop(bytes);
        // 手动安装允许缓存写入失败，预下载必须确认实际保存的内容能通过校验。
        if read(digest, size).await.is_none() {
            return Err(AppCommandError::io_error("未能保存更新缓存"));
        }
    }
    Ok(())
}
