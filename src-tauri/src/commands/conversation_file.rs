use crate::acp::capability_policy::monitor_file_upload;
use crate::acp::model_gateway::file_upload::{FileDescriptor, FileTransfer};
use crate::app_error::AppCommandError;
use crate::commands::skill_market::client;
use sea_orm::DatabaseConnection;
use std::{path::Path, sync::LazyLock};
use tokio::sync::Semaphore;

const MAX_UPLOADS: usize = 2;
static UPLOADS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(MAX_UPLOADS));

pub(crate) async fn prepare(
    db: &DatabaseConnection,
    path: &Path,
    mime: &str,
) -> Result<Option<String>, AppCommandError> {
    let monitor = monitor_file_upload(None).await?;
    monitor.run_until_revoked(register(db, path, mime)).await?
}

pub(crate) fn managed_context(
    context: Option<&crate::commands::chat_image::ChatImageResourceContext>,
) -> bool {
    use crate::models::AgentType;
    let Some(context) = context else { return true };
    let Some(agent) = context.agent_type else {
        return false;
    };
    if !matches!(agent, AgentType::Codex | AgentType::ClaudeCode) {
        return false;
    }
    let Some(model) = context
        .model_id
        .as_deref()
        .filter(|model| !model.is_empty())
    else {
        return true;
    };
    let model = model.strip_prefix("iyw-claw/").unwrap_or(model);
    crate::acp::provider_overlay::managed_model_ids_for(agent).contains(&model)
}

async fn register(
    db: &DatabaseConnection,
    path: &Path,
    mime: &str,
) -> Result<Option<String>, AppCommandError> {
    let _permit = UPLOADS
        .acquire()
        .await
        .map_err(|_| AppCommandError::network("附件上传队列已关闭"))?;
    let token = crate::commands::iyw_account::iyw_account_access_token_core(db)
        .await?
        .ok_or_else(|| AppCommandError::authentication_failed("请先登录"))?;
    let scope = crate::acp::model_gateway::account_scope(token.expose())
        .map_err(|error| AppCommandError::authentication_failed(error.message))?;
    let api_url = client::endpoint("/v1/files")?.to_string();
    let client = client::http_client()?;
    let path = path.to_owned();
    let mime = mime.to_owned();
    let (descriptor, file) =
        tokio::task::spawn_blocking(move || FileDescriptor::from_file(&path, &mime))
            .await
            .map_err(|_| AppCommandError::io_error("附件读取任务失败"))?
            .map_err(|error| AppCommandError::io_error(error.message))?;
    let result = FileTransfer {
        client: &client,
        api_url: &api_url,
        token: token.expose(),
        scope,
    }
    .upload(&descriptor, file)
    .await;
    scope
        .check(token.expose())
        .map_err(|error| AppCommandError::authentication_failed(error.message))?;
    match result {
        Ok(registered) => Ok(Some(registered.file_id)),
        Err(error) => {
            tracing::warn!(target: "model_gateway", code = error.code,
                status = error.status.as_u16(), reason = error.message,
                "attachment upload failed; retaining verified local file reference");
            Ok(None)
        }
    }
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn prepare_conversation_file(
    db: tauri::State<'_, crate::db::AppDatabase>,
    path: String,
    mime_type: String,
    resource_context: Option<crate::commands::chat_image::ChatImageResourceContext>,
) -> Result<Option<String>, AppCommandError> {
    if !managed_context(resource_context.as_ref()) {
        return Ok(None);
    }
    prepare(&db.conn, Path::new(&path), &mime_type).await
}
