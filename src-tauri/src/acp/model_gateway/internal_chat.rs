//! 宿主结构化调用直接交给本机网关，同其他请求共用鉴权、限额、白名单、重试和关闭处理。
use super::{active_base, forward, route_selection::RouteSelection, Runtime};
use crate::acp::model_gateway_chat::ModelGatewayChatConfig;
use crate::app_error::AppCommandError;
use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use serde_json::Value;
use std::sync::Arc;

const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const CHAT: &str = "/v1/chat/completions";

fn active_runtime(url: &str) -> Option<Arc<Runtime>> {
    let guard = active_base().read().ok()?;
    let active = guard.as_ref()?;
    if url.strip_suffix(CHAT)? != active.base {
        return None;
    }
    active.runtime.upgrade()
}

pub(crate) async fn send(
    config: &ModelGatewayChatConfig,
    payload: &Value,
    selection: &RouteSelection,
) -> Result<(StatusCode, String), AppCommandError> {
    let runtime = active_runtime(&config.api_url)
        .ok_or_else(|| AppCommandError::network("Local model gateway unavailable"))?;
    let data = serde_json::to_vec(payload)
        .map_err(|_| AppCommandError::invalid_input("Invalid structured request"))?;
    let request = Request::post(format!("{}{CHAT}", runtime.prefix))
        .header("host", runtime.authority.as_str())
        .header("authorization", format!("Bearer {}", config.api_key))
        .header("token", config.api_key.as_str())
        .header("content-type", "application/json")
        .extension(selection.clone())
        .body(Body::from(data))
        .map_err(|_| AppCommandError::invalid_input("Invalid local model request"))?;
    tokio::time::timeout(config.timeout, async move {
        let response = forward::respond(runtime, None, request).await;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), MAX_RESPONSE_BYTES)
            .await
            .map_err(|_| AppCommandError::network("Invalid local model response"))?;
        Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
    })
    .await
    .map_err(|_| AppCommandError::network("Local model request timed out"))?
}
