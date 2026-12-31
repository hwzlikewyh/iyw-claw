use std::sync::Arc;

use axum::{extract::Extension, Json};
use serde::Deserialize;
use serde_json::Value;

use crate::acp::model_availability::ModelAvailability;
use crate::app_error::AppCommandError;
use crate::app_state::AppState;
use crate::commands::model_availability::{get_core, set_core};

pub async fn get(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<Value>, AppCommandError> {
    Ok(Json(get_core(&state.db.conn).await?))
}

#[derive(Deserialize)]
pub struct SetParams {
    pub settings: ModelAvailability,
}

pub async fn set(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<SetParams>,
) -> Result<Json<Value>, AppCommandError> {
    let saved = set_core(&state.db.conn, &state.emitter, params.settings).await?;
    Ok(Json(saved))
}
