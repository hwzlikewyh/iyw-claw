use crate::app_error::AppCommandError;
use crate::app_state::AppState;
use crate::commands::update_center::{self, Host, Inventory, Operation, Section};
use axum::{extract::Extension, Json};
use std::sync::Arc;

#[derive(serde::Deserialize)]
pub struct Check {
    section: Section,
}

#[derive(serde::Deserialize)]
pub struct Action {
    operation: Operation,
}

pub async fn inventory(
    Extension(state): Extension<Arc<AppState>>,
    Json(input): Json<Check>,
) -> Result<Json<Inventory>, AppCommandError> {
    update_center::inventory(&state.db, &state.agent_catalog, input.section)
        .await
        .map(Json)
}

pub async fn operation(
    Extension(state): Extension<Arc<AppState>>,
    Json(input): Json<Action>,
) -> Result<Json<String>, AppCommandError> {
    let refresh = input.operation.refresh_sessions();
    let host = Host {
        db: &state.db,
        manager: &state.connection_manager,
        emitter: &state.emitter,
    };
    let result = update_center::operate(host, input.operation).await?;
    if refresh {
        crate::commands::mcp::refresh_running_sessions(
            &state.connection_manager,
            &state.db,
            &state.data_dir,
        )
        .await;
    }
    Ok(Json(result))
}
