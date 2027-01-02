use axum::http::{HeaderMap, StatusCode};

use super::{error::GatewayError, Runtime};

const MAX_AUTH_TOKEN_BYTES: usize = 8192;

const HOP_HEADERS: &[&str] = &[
    "host",
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "content-length",
];

pub(super) fn authenticate(
    runtime: &Runtime,
    headers: &axum::http::HeaderMap,
) -> Result<(), GatewayError> {
    let host = headers.get("host").and_then(|value| value.to_str().ok());
    if host != Some(runtime.authority.as_str()) || headers.contains_key("origin") {
        return Err(GatewayError {
            status: StatusCode::FORBIDDEN,
            code: "local_gateway_forbidden",
            message: "Local gateway authority is invalid",
        });
    }
    Ok(())
}

pub(super) fn rewritable(headers: &axum::http::HeaderMap) -> bool {
    headers
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"))
        })
        && !headers
            .get("content-encoding")
            .is_some_and(|value| value != "identity")
}

pub(super) fn filtered(headers: &HeaderMap) -> HeaderMap {
    let mut result = headers.clone();
    for connection in headers
        .get_all("connection")
        .iter()
        .filter_map(|value| value.to_str().ok())
    {
        for name in connection.split(',').map(str::trim) {
            result.remove(name);
        }
    }
    for name in HOP_HEADERS {
        result.remove(*name);
    }
    result.remove("origin");
    result.remove("referer");
    // 路由选择只由宿主本地设置注入，不透传 SDK 或调用方自带的值。
    result.remove(super::route_selection::ROUTE_GROUP_HEADER);
    result.remove(super::route_selection::CHANNEL_HEADER);
    result
}

// 远山 SDK 从 request-id 生成消息回执，与 Fusion 账本用的 x-request-id 保持一致。
pub(super) fn align_message_receipt(path: &str, response: &mut reqwest::Response) {
    if !response.status().is_success() || !matches!(path, "/anthropic/v1/messages" | "/v1/messages")
    {
        return;
    }
    let headers = response.headers_mut();
    let Some(id) = headers.get("x-request-id") else {
        return;
    };
    if id
        .to_str()
        .is_ok_and(crate::acp::runtime_task_receipts::valid_request_id)
    {
        headers.insert("request-id", id.clone());
    }
}

pub(super) fn token(headers: &HeaderMap) -> Result<String, GatewayError> {
    let value = headers
        .get("token")
        .or_else(|| headers.get("authorization"))
        .or_else(|| headers.get("x-api-key"))
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let value = value.trim();
    let value = match value.split_once(' ') {
        Some((scheme, token)) if scheme.eq_ignore_ascii_case("Bearer") => token.trim(),
        _ => value,
    };
    if value.is_empty() || value.len() > MAX_AUTH_TOKEN_BYTES {
        return Err(GatewayError::unauthorized());
    }
    Ok(value.to_owned())
}
