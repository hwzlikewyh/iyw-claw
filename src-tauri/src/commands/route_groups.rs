//! 路由组 / 渠道选择的用户侧命令。
//!
//! `/v1/channel-options` 与 `/v1/route-groups/list` 走 Fusion 用户端鉴权；网络异常或
//! 接口暂不可用时返回空列表，模型选择器仍可正常使用。
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
#[cfg(feature = "tauri-runtime")]
use tauri::State;

use crate::acp::model_gateway::route_selection::{self, RouteSelection};
use crate::app_error::AppCommandError;
#[cfg(feature = "tauri-runtime")]
use crate::db::AppDatabase;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);

fn fusion_endpoint(path: &str) -> String {
    let base = crate::acp::provider_overlay::cloud_model_gateway_base_url();
    let base = base.trim_end_matches('/');
    let versioned = if base.ends_with("/v1") {
        base.to_string()
    } else {
        format!("{base}/v1")
    };
    format!("{versioned}/{}", path.trim_start_matches('/'))
}

async fn access_token(conn: &sea_orm::DatabaseConnection) -> Option<String> {
    crate::commands::iyw_account::iyw_account_access_token_core(conn)
        .await
        .ok()
        .flatten()
        .map(|token| token.expose().to_string())
}

async fn request_json(
    method: reqwest::Method,
    path: &str,
    token: &str,
) -> Result<Value, AppCommandError> {
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|error| AppCommandError::network("无法初始化网络请求").with_detail(error.to_string()))?;
    let url = fusion_endpoint(path);
    let mut request = client.request(method, &url).header("token", token);
    if path.starts_with("route-groups/") {
        request = request.json(&json!({}));
    }
    let response = request.send().await.map_err(|error| {
        AppCommandError::network("无法获取路由组数据").with_detail(error.to_string())
    })?;
    if !response.status().is_success() {
        return Err(AppCommandError::network("路由组数据请求失败")
            .with_detail(response.status().to_string()));
    }
    response
        .json::<Value>()
        .await
        .map_err(|error| AppCommandError::network("路由组数据格式无效").with_detail(error.to_string()))
}

pub async fn channel_options_core(
    conn: &sea_orm::DatabaseConnection,
) -> Result<Value, AppCommandError> {
    let Some(token) = access_token(conn).await else {
        return Ok(json!({ "models": [] }));
    };
    match request_json(reqwest::Method::GET, "channel-options", &token).await {
        Ok(payload) => Ok(payload),
        Err(error) => {
            tracing::warn!(code = ?error.code, message = %error.message, "[RouteGroups] channel options unavailable; falling back to empty list");
            Ok(json!({ "models": [] }))
        }
    }
}

pub async fn route_groups_core(
    conn: &sea_orm::DatabaseConnection,
) -> Result<Value, AppCommandError> {
    let Some(token) = access_token(conn).await else {
        return Ok(json!({ "groups": [] }));
    };
    match request_json(reqwest::Method::POST, "route-groups/list", &token).await {
        Ok(payload) => Ok(payload),
        Err(error) => {
            tracing::warn!(code = ?error.code, message = %error.message, "[RouteGroups] route groups unavailable; falling back to empty list");
            Ok(json!({ "groups": [] }))
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSelectionInput {
    #[serde(default)]
    pub route_group: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
}

fn selection_value(selection: RouteSelection) -> Value {
    serde_json::to_value(selection).unwrap_or_else(|_| json!({ "routeGroup": null, "channel": null }))
}

pub fn route_selection_get_core() -> Value {
    selection_value(route_selection::current())
}

pub fn route_selection_set_core(input: RouteSelectionInput) -> Value {
    selection_value(route_selection::update(input.route_group, input.channel))
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn iyw_route_groups_list(
    db: State<'_, AppDatabase>,
) -> Result<Value, AppCommandError> {
    route_groups_core(&db.conn).await
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub async fn iyw_channel_options_list(
    db: State<'_, AppDatabase>,
) -> Result<Value, AppCommandError> {
    channel_options_core(&db.conn).await
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub fn iyw_route_selection_get() -> Value {
    route_selection_get_core()
}

#[cfg(feature = "tauri-runtime")]
#[tauri::command]
pub fn iyw_route_selection_set(
    route_group: Option<String>,
    channel: Option<String>,
) -> Value {
    route_selection_set_core(RouteSelectionInput {
        route_group,
        channel,
    })
}
