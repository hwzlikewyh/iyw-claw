use std::sync::Arc;

use axum::{extract::Extension, Json};
use serde::Deserialize;

use crate::app_error::AppCommandError;
use crate::app_state::AppState;
use crate::commands::iyw_account::{
    account_session_fingerprint, disconnect_agents_after_session_change,
    iyw_account_get_profile_core, iyw_account_get_wechat_qrcode_core, iyw_account_list_models_core,
    iyw_account_login_with_password_core, iyw_account_logout_core,
    iyw_account_poll_wechat_login_core, IywAccountProfile, IywWechatPollingResult, IywWechatQrcode,
};
use crate::models::agent::AgentType;

#[derive(Deserialize)]
pub struct AccountAuthParams {
    pub request: crate::commands::iyw_account::IywAccountAuthRequest,
}

pub async fn authenticate(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<AccountAuthParams>,
) -> Result<Json<crate::commands::iyw_account::IywLoginResult>, AppCommandError> {
    let _switch_guard =
        crate::commands::iyw_account::iyw_account_switch_guard(&params.request.action)?;
    if params.request.action == "switch_workspace"
        && state.connection_manager.has_active_account_turns().await
    {
        return Err(AppCommandError::permission_denied(
            "请先完成或停止正在运行的任务，再切换空间",
        ));
    }
    let previous_session = account_session_fingerprint(&state.db.conn).await;
    let result = crate::commands::iyw_account::iyw_account_auth_core(
        &state.db.conn,
        params.request.action,
        params.request.data,
    )
    .await;
    disconnect_agents_after_session_change(
        &state.db.conn,
        &state.connection_manager,
        previous_session,
    )
    .await;
    Ok(Json(result?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListModelsParams {
    pub agent_type: Option<AgentType>,
}

pub async fn list_models(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<ListModelsParams>,
) -> Result<Json<serde_json::Value>, AppCommandError> {
    let payload = iyw_account_list_models_core(&state.db.conn, params.agent_type).await?;
    state.connection_manager.refresh_model_catalog_staleness(&state.db).await;
    Ok(Json(payload))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PollWechatLoginParams {
    pub qr_token: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsByTypeParams {
    pub model_type: String,
}

pub async fn models_by_type(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<ModelsByTypeParams>,
) -> Result<Json<serde_json::Value>, AppCommandError> {
    Ok(Json(
        crate::commands::iyw_account::iyw_account_models_by_type_core(
            &state.db.conn,
            params.model_type,
        )
        .await?,
    ))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordLoginParams {
    pub username: String,
    pub password: String,
}

pub async fn get_wechat_qrcode() -> Result<Json<IywWechatQrcode>, AppCommandError> {
    Ok(Json(iyw_account_get_wechat_qrcode_core().await?))
}

pub async fn poll_wechat_login(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<PollWechatLoginParams>,
) -> Result<Json<IywWechatPollingResult>, AppCommandError> {
    let previous_session = account_session_fingerprint(&state.db.conn).await;
    let result = iyw_account_poll_wechat_login_core(&state.db.conn, params.qr_token).await;
    disconnect_agents_after_session_change(
        &state.db.conn,
        &state.connection_manager,
        previous_session,
    )
    .await;
    Ok(Json(result?))
}

pub async fn login_with_password(
    Extension(state): Extension<Arc<AppState>>,
    Json(params): Json<PasswordLoginParams>,
) -> Result<Json<IywAccountProfile>, AppCommandError> {
    let previous_session = account_session_fingerprint(&state.db.conn).await;
    let result =
        iyw_account_login_with_password_core(&state.db.conn, params.username, params.password).await;
    disconnect_agents_after_session_change(
        &state.db.conn,
        &state.connection_manager,
        previous_session,
    )
    .await;
    Ok(Json(result?))
}

pub async fn get_profile(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<IywAccountProfile>, AppCommandError> {
    let previous_session = account_session_fingerprint(&state.db.conn).await;
    let result = iyw_account_get_profile_core(&state.db.conn).await;
    disconnect_agents_after_session_change(
        &state.db.conn,
        &state.connection_manager,
        previous_session,
    )
    .await;
    Ok(Json(result?))
}

pub async fn logout(
    Extension(state): Extension<Arc<AppState>>,
) -> Result<Json<()>, AppCommandError> {
    let previous_session = account_session_fingerprint(&state.db.conn).await;
    let result = iyw_account_logout_core(&state.db.conn).await;
    disconnect_agents_after_session_change(
        &state.db.conn,
        &state.connection_manager,
        previous_session,
    )
    .await;
    result?;
    Ok(Json(()))
}
