use std::time::Duration;

use axum::{body::Bytes, http::StatusCode};
use futures_util::{stream, StreamExt};
use reqwest::{Response, ResponseBuilderExt};
use tokio::time::{timeout_at, Instant};

const MAX_ERROR_BYTES: usize = 8 * 1024;
const ERROR_READ_TIMEOUT: Duration = Duration::from_millis(500);
const SESSION_BINDING_UNAVAILABLE: &str = "strict_session_binding_unavailable";

#[derive(Clone)]
pub(super) struct PointError(pub &'static str);

// 仅标记 Fusion 在模型调用前明确拒绝的余额查询。
#[derive(Clone)]
pub(super) struct BalanceCheckFailed;

#[derive(Clone)]
pub(super) struct FileInputError(pub &'static str);

// 仅探测有界的 JSON 错误；已读取的正文和读取错误均交还原响应流。
pub(super) async fn inspect(
    mut response: Response,
    deadline: Instant,
    can_recover_session_image: bool,
) -> Response {
    if !matches!(
        response.status(),
        StatusCode::BAD_REQUEST
            | StatusCode::PAYMENT_REQUIRED
            | StatusCode::SERVICE_UNAVAILABLE
            | StatusCode::UNPROCESSABLE_ENTITY
            | StatusCode::BAD_GATEWAY
            | StatusCode::GATEWAY_TIMEOUT
    ) || !super::forward::rewritable(response.headers())
    {
        return response;
    }
    let mut prefix = Vec::new();
    let limit = deadline.min(Instant::now() + ERROR_READ_TIMEOUT);
    let error = timeout_at(limit, read_error(&mut response, &mut prefix))
        .await
        .ok()
        .flatten();
    if prefix.is_empty() {
        return response;
    }
    let mut response = replay(response, prefix);
    let Some(error) = error else { return response };
    if session_binding_unavailable(&error) || input_image_failure(&error) {
        if can_recover_session_image {
            inspect_session_image(&mut response, &error, deadline);
        }
        // 旧版 Fusion 可能只在 message 中保留图片准备错误。不要触发文档回退或整轮重放。
        stop_sdk_retry(response.headers_mut());
    } else if response.status() == StatusCode::BAD_REQUEST {
        if let Some(location) = super::image_fallback::RejectedImage::parse(&error, None) {
            response.extensions_mut().insert(location);
        }
    } else if let Some(code) = known_code(&error) {
        mark_known_error(&mut response, &error, code);
    }
    response
}

fn mark_known_error(response: &mut Response, error: &serde_json::Value, code: &'static str) {
    if !code.starts_with("points_") && code != "insufficient_points" {
        response.extensions_mut().insert(FileInputError(code));
        return;
    }
    response.extensions_mut().insert(PointError(code));
    if response.status() == StatusCode::SERVICE_UNAVAILABLE
        && code == "points_balance_unavailable"
        && error["error"]["type"] == "service_unavailable"
        && error["error"]["message"] == "点数余额暂时无法查询"
        && relay_error_envelope(error)
    {
        response.extensions_mut().insert(BalanceCheckFailed);
    }
}

fn relay_error_envelope(value: &serde_json::Value) -> bool {
    value.as_object().is_some_and(|fields| fields.len() == 1)
        && value["error"]
            .as_object()
            .is_some_and(|fields| fields.len() == 3)
}

fn inspect_session_image(response: &mut Response, error: &serde_json::Value, deadline: Instant) {
    if response.status() != StatusCode::BAD_GATEWAY
        || response
            .headers()
            .get("x-should-retry")
            .is_none_or(|value| value != "false")
        || !relay_error_envelope(error)
    {
        return;
    }
    if let Some(location) = super::image_fallback::RejectedImage::parse(error, Some(deadline)) {
        response.extensions_mut().insert(location);
    }
}

fn input_image_failure(value: &serde_json::Value) -> bool {
    let error = &value["error"];
    match error["code"].as_str() {
        Some("image_resource_unavailable" | "image_storage_unavailable") => true,
        Some("upstream_timeout") => {
            error["message"] == "image preparation exceeded the upstream wait budget"
        }
        Some("upstream_failed") => matches!(
            error["message"].as_str(),
            Some("stored input image is unavailable" | "inline image could not be stored")
        ),
        _ => false,
    }
}

pub(super) fn stop_sdk_retry(headers: &mut axum::http::HeaderMap) {
    headers.remove("retry-after");
    headers.remove("retry-after-ms");
    headers.insert(
        "x-should-retry",
        axum::http::HeaderValue::from_static("false"),
    );
}

fn session_binding_unavailable(value: &serde_json::Value) -> bool {
    let error = &value["error"];
    if error["code"].as_str() == Some(SESSION_BINDING_UNAVAILABLE) {
        return true;
    }
    let Some(message) = error["message"].as_str().or_else(|| error.as_str()) else {
        return false;
    };
    message
        .trim()
        .strip_prefix(SESSION_BINDING_UNAVAILABLE)
        .is_some_and(|tail| {
            tail.is_empty() || (tail.starts_with(" (request id: ") && tail.ends_with(')'))
        })
}

async fn read_error(
    response: &mut Response,
    prefix: &mut Vec<Result<Bytes, reqwest::Error>>,
) -> Option<serde_json::Value> {
    let mut body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                let oversized = body.len().saturating_add(chunk.len()) > MAX_ERROR_BYTES;
                if !oversized {
                    body.extend_from_slice(&chunk);
                }
                prefix.push(Ok(chunk));
                if oversized {
                    return None;
                }
            }
            Ok(None) => break,
            Err(error) => {
                prefix.push(Err(error));
                return None;
            }
        }
    }
    serde_json::from_slice(&body).ok()
}

fn known_code(value: &serde_json::Value) -> Option<&'static str> {
    match value.pointer("/error/code")?.as_str()? {
        "points_balance_unavailable" => Some("points_balance_unavailable"),
        "points_quota_exceeded" => Some("points_quota_exceeded"),
        "insufficient_points" => Some("insufficient_points"),
        "file_type_unsupported" => Some("file_type_unsupported"),
        "deepseek_file_invalid_request" => Some("deepseek_file_invalid_request"),
        "deepseek_file_capacity_exceeded" => Some("deepseek_file_capacity_exceeded"),
        "deepseek_file_upload_result_unknown" => Some("deepseek_file_upload_result_unknown"),
        "deepseek_file_transport" => Some("deepseek_file_transport"),
        "deepseek_file_response" => Some("deepseek_file_response"),
        "deepseek_file_upload" => Some("deepseek_file_upload"),
        "deepseek_file_verify" => Some("deepseek_file_verify"),
        "deepseek_file_list" => Some("deepseek_file_list"),
        "deepseek_file_rate_limit" => Some("deepseek_file_rate_limit"),
        _ => None,
    }
}

fn replay(response: Response, prefix: Vec<Result<Bytes, reqwest::Error>>) -> Response {
    let mut builder = axum::http::Response::builder()
        .status(response.status())
        .version(response.version());
    *builder.headers_mut().expect("valid response status") = response.headers().clone();
    *builder.extensions_mut().expect("valid response status") = response.extensions().clone();
    let builder = builder.url(response.url().clone());
    let body = reqwest::Body::wrap_stream(stream::iter(prefix).chain(response.bytes_stream()));
    builder
        .body(body)
        .expect("unchanged response metadata")
        .into()
}
