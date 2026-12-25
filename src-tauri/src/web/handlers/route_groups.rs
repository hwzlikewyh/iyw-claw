use std::sync::Arc;

use axum::{extract::Extension, Json};
use serde_json::Value;

use crate::app_error::AppCommandError;
use crate::app_state::AppState;
use crate::commands::route_groups::{
    channel_options_core, route_groups_core, route_selection_get_core, route_selection_set_core,
    RouteSelectionInput,
};

pub async fn list_groups(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<Value>, AppCommandError> {
    Ok(Json(route_groups_core(&state.db.conn).await?))
}

pub async fn channel_options(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<Value>, AppCommandError> {
    Ok(Json(channel_options_core(&state.db.conn).await?))
}

pub async fn selection_get() -> Json<Value> {
    Json(route_selection_get_core())
}

pub async fn selection_set(Json(input): Json<RouteSelectionInput>) -> Json<Value> {
    Json(route_selection_set_core(input))
}
