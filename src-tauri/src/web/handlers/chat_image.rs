use std::path::PathBuf;
use std::sync::Arc;

use axum::{extract::Extension, Json};
use serde::Deserialize;

use crate::acp::capability_policy::monitor_file_upload;
use crate::app_error::AppCommandError;
use crate::app_state::AppState;
use crate::commands::chat_image::{
    prepare_chat_image_core, PrepareChatImageRequest, PreparedChatImage,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareChatImageParams {
    pub path: String,
    pub chat_dir: Option<String>,
    pub session_id: Option<String>,
    pub resource_context: Option<crate::commands::chat_image::ChatImageResourceContext>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepareFileParams {
    path: String,
    mime_type: String,
    resource_context: Option<crate::commands::chat_image::ChatImageResourceContext>,
}

pub async fn prepare_conversation_file(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<PrepareFileParams>,
) -> Result<Json<Option<String>>, AppCommandError> {
    if !crate::commands::conversation_file::managed_context(params.resource_context.as_ref()) {
        return Ok(Json(None));
    }
    let path = tokio::fs::canonicalize(params.path)
        .await
        .map_err(AppCommandError::io)?;
    crate::commands::conversation_file::prepare(&state.db.conn, &path, &params.mime_type)
        .await
        .map(|id| Json(Some(id)))
}

pub async fn prepare_chat_image(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<PrepareChatImageParams>,
) -> Result<Json<PreparedChatImage>, AppCommandError> {
    let monitor = monitor_file_upload(None).await?;
    prepare_chat_image_core(
        &state.db.conn,
        PrepareChatImageRequest {
            path: PathBuf::from(params.path),
            data_dir: state.data_dir.clone(),
            chat_dir: params.chat_dir.map(PathBuf::from),
            session_id: params.session_id,
            display_name: None,
            resource_context: params.resource_context,
        },
        &monitor,
    )
    .await
    .map(Json)
}
