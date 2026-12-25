use super::types::{SkillInstallPlan, SkillInstallPlanItem};
use crate::app_error::AppCommandError;
use crate::commands::update_center::cache;
use sea_orm::DatabaseConnection;

pub(super) async fn read(item: &SkillInstallPlanItem, size: u64) -> Option<Vec<u8>> {
    let digest = &item.download.object_sha256;
    let path = cache::lookup(digest, size).await?;
    let bytes = tokio::fs::read(path).await.ok()?;
    (bytes.len() as u64 == size
        && crate::acp::skill_package::hash_bytes(&bytes).eq_ignore_ascii_case(digest))
    .then_some(bytes)
}

pub(super) async fn prepare(
    conn: &DatabaseConnection,
    plan: &SkillInstallPlan,
) -> Result<(), AppCommandError> {
    for item in &plan.items {
        let digest = &item.download.object_sha256;
        if digest.is_empty() || item.download.artifact_size == 0 {
            return Err(AppCommandError::invalid_input("此版本仅支持安装时下载"));
        }
        if let Some(bytes) = read(item, item.download.artifact_size).await {
            super::install::validate_downloaded_package(&bytes, item)?;
            continue;
        }
        let bytes = super::download_ticket::download_package(conn, item, |_, _| {}).await?;
        super::install_plan::validate_downloaded_artifact_size(item, bytes.len())?;
        if !crate::acp::skill_package::hash_bytes(&bytes).eq_ignore_ascii_case(digest) {
            return Err(AppCommandError::invalid_input("更新包校验失败"));
        }
        super::install::validate_downloaded_package(&bytes, item)?;
        let staging = cache::staging()?;
        let path = staging.path().join("package");
        tokio::fs::write(&path, bytes)
            .await
            .map_err(|_| AppCommandError::io_error("无法写入更新缓存"))?;
        cache::publish(digest, &path).await?;
    }
    Ok(())
}
