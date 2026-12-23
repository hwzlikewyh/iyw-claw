use std::sync::Arc;

use axum::{extract::Extension, Json};
use serde::Deserialize;

use crate::app_error::AppCommandError;
use crate::app_state::AppState;
use crate::commands::announcement::{
    iyw_announcements_dismiss_today_core, iyw_announcements_list_core,
    iyw_announcements_mark_read_core, iyw_announcements_state_get_core, AnnouncementState,
};

pub async fn list(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<Vec<crate::commands::announcement::AnnouncementItem>>, AppCommandError> {
    let items = iyw_announcements_list_core(&state.db.conn).await?;
    Ok(Json(items))
}

pub async fn state_get(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<AnnouncementState>, AppCommandError> {
    Ok(Json(iyw_announcements_state_get_core(&state.db.conn).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkReadParams {
    pub ids: Vec<String>,
}

pub async fn mark_read(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<MarkReadParams>,
) -> Result<Json<serde_json::Value>, AppCommandError> {
    iyw_announcements_mark_read_core(&state.db.conn, params.ids).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DismissParams {
    pub id: String,
}

pub async fn dismiss_today(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<DismissParams>,
) -> Result<Json<serde_json::Value>, AppCommandError> {
    iyw_announcements_dismiss_today_core(&state.db.conn, params.id).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}
