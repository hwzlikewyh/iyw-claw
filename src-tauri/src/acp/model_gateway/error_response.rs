use std::time::Duration;

use axum::{body::Bytes, http::StatusCode};
use futures_util::{stream, StreamExt};
use reqwest::{Response, ResponseBuilderExt};
use tokio::time::{timeout_at, Instant};

const MAX_ERROR_BYTES: usize = 8 * 1024;
const ERROR_READ_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Clone)]
pub(super) struct PointError(pub &'static str);

// 仅探测有界的 JSON 错误；已读取的正文和读取错误均交还原响应流。
pub(super) async fn inspect(mut response: Response, deadline: Instant) -> Response {
    if !matches!(
        response.status(),
        StatusCode::PAYMENT_REQUIRED | StatusCode::SERVICE_UNAVAILABLE
    ) || !super::forward::rewritable(response.headers())
    {
        return response;
    }
    let mut prefix = Vec::new();
    let limit = deadline.min(Instant::now() + ERROR_READ_TIMEOUT);
    let code = timeout_at(limit, read_code(&mut response, &mut prefix))
        .await
        .ok()
        .flatten();
    if prefix.is_empty() {
        return response;
    }
    let mut response = replay(response, prefix);
    if let Some(code) = code {
        response.extensions_mut().insert(PointError(code));
    }
    response
}

async fn read_code(
    response: &mut Response,
    prefix: &mut Vec<Result<Bytes, reqwest::Error>>,
) -> Option<&'static str> {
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
    let value: serde_json::Value = serde_json::from_slice(&body).ok()?;
    match value.pointer("/error/code")?.as_str()? {
        "points_balance_unavailable" => Some("points_balance_unavailable"),
        "points_quota_exceeded" => Some("points_quota_exceeded"),
        "insufficient_points" => Some("insufficient_points"),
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
