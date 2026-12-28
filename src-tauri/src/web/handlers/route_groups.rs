use axum::Json;
use serde_json::Value;

use crate::commands::route_groups::{
    route_selection_get_core, route_selection_set_core, RouteSelectionInput,
};

pub async fn selection_get() -> Json<Value> {
    Json(route_selection_get_core())
}

pub async fn selection_set(Json(input): Json<RouteSelectionInput>) -> Json<Value> {
    Json(route_selection_set_core(input))
}
