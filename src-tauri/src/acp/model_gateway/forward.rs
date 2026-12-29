use std::sync::Arc;
use std::time::Instant;

use axum::{
    body::Body,
    extract::{Request, State, WebSocketUpgrade},
    http::{Method, StatusCode},
    response::{IntoResponse, Response},
};
use futures_util::{stream, StreamExt};
use tracing::Instrument;

use super::{
    error::GatewayError,
    headers,
    retry::CloudRequest,
    retry_progress::RetryTurn,
    rewrite::{self, Output},
    spool::Spool,
    target, Runtime,
};

pub(super) async fn handle(
    State(runtime): State<Arc<Runtime>>,
    socket: Result<WebSocketUpgrade, axum::extract::ws::rejection::WebSocketUpgradeRejection>,
    request: Request,
) -> Response {
    let span = super::diagnostics::request_span(&runtime, request.method());
    async move {
        tracing::info!(target: "model_gateway", phase = "received", "local model request received");
        let stop = runtime.shutdown.clone();
        let result = tokio::select! {
            _ = stop.cancelled() => Err(GatewayError::unavailable("Local model gateway is stopping")),
            result = dispatch(runtime, socket.ok(), request) => result,
        };
        match result {
            Ok(response) => response,
            Err(error) => error.into_response(),
        }
    }
    .instrument(span)
    .await
}

async fn dispatch(
    runtime: Arc<Runtime>,
    socket: Option<WebSocketUpgrade>,
    request: Request,
) -> Result<Response, GatewayError> {
    let (parts, body) = request.into_parts();
    authenticate(&runtime, &parts.headers)?;
    let path = parts
        .uri
        .path()
        .strip_prefix(&runtime.prefix)
        .ok_or_else(|| GatewayError::input("Invalid local model endpoint"))?;
    let (path, binding) = super::binding::resolve(path, &parts.headers)?;
    let mut target = reqwest::Url::parse(&target::resolve(&runtime.upstream, &path)?)
        .map_err(|_| GatewayError::input("Invalid model gateway target"))?;
    target.set_query(parts.uri.query());
    let token = headers::token(&parts.headers)?;
    super::auth::check(&token)?;
    let permit = runtime
        .requests
        .clone()
        .try_acquire_owned()
        .map_err(|_| GatewayError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code: "local_gateway_busy",
            message: "Local model gateway is at capacity",
        })?;
    if let Some(socket) = socket {
        return super::websocket::upgrade(
            runtime,
            (socket, parts.headers, target.to_string()),
            (path, token, permit, binding),
        )
        .await;
    }
    if !matches!(parts.method, Method::GET | Method::POST) {
        return Err(GatewayError::input("Unsupported model HTTP method"));
    }
    forward_http(
        runtime,
        (parts, body),
        (path, token, target, permit, binding),
    )
    .await
}

fn authenticate(runtime: &Runtime, headers: &axum::http::HeaderMap) -> Result<(), GatewayError> {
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

async fn forward_http(
    runtime: Arc<Runtime>,
    (mut parts, body): (axum::http::request::Parts, Body),
    (path, token, target, permit, binding): (
        String,
        String,
        reqwest::Url,
        tokio::sync::OwnedSemaphorePermit,
        Option<super::binding::SessionKey>,
    ),
) -> Result<Response, GatewayError> {
    let started = Instant::now();
    let scope = super::auth::scope(&token)?;
    let retry_turn = RetryTurn::bind(&runtime.connections, binding.as_ref(), &path).await?;
    let route = retry_turn.as_ref().and_then(RetryTurn::route);
    // 只有路由组需要上报实际模型：请求模型名只是组的入口，Fusion 决定这一轮真正用哪个模型。
    // 其余情况沿用解析器从 agent transcript 读到的模型名，不改变既有展示。
    let report_turn_model = route.is_some_and(|route| {
        super::route_groups::is_route_group_model(&route.selected)
            && reports_turn_model(&path)
    });
    // 上报实际模型用：重试与回退会把回合句柄带进 CloudRequest，这里先留一份。
    let turn_notifier = retry_turn.as_ref().map(RetryTurn::notifier);
    if parts.method == Method::POST && route.is_some() && !rewritable(&parts.headers) {
        return Err(GatewayError::input(
            "Model routing requires uncompressed JSON",
        ));
    }
    let deadline = tokio::time::Instant::now() + super::limits::PREPARE_TIMEOUT;
    let body = tokio::time::timeout_at(deadline, Spool::receive(body))
        .await
        .map_err(|_| GatewayError::input("Local request body timed out"))??;
    let original_bytes = body.len();
    let count_key = if parts.method == Method::POST
        && path.ends_with("/messages/count_tokens")
        && rewritable(&parts.headers)
        && target.query().is_none()
    {
        super::token_count::CountKey::from_request(&body, scope, (&path, route))
    } else {
        None
    };
    if let Some(cached) = count_key
        .as_ref()
        .and_then(|key| runtime.token_counts.rejection(key))
    {
        scope.check(&token)?;
        return Ok(cached);
    }
    let prepared = tokio::time::timeout_at(
        deadline,
        prepare_body(
            &runtime,
            (&mut parts.headers, body),
            (&path, &token, scope, route),
        ),
    )
    .await
    .map_err(|_| {
        GatewayError::unavailable("Model request preparation exceeded the time budget")
    })??;
    scope.check(&token)?;
    let body = match prepared {
        Output::Request(body) => body,
        Output::Prepared(asset) => return Ok(prepared_response(asset, original_bytes, started)),
    };
    let final_bytes = body.len();
    let mut forwarded_headers = headers::filtered(&parts.headers);
    super::route_selection::current().apply(&mut forwarded_headers);
    let request = CloudRequest {
        client: &runtime.client,
        method: parts.method,
        target,
        headers: forwarded_headers,
        token: &token,
        scope,
        content_length: final_bytes,
        retry_turn,
    };
    let mut response =
        super::file_fallback::send(&runtime, request, (body.into_upload(), &path)).await?;
    headers::align_message_receipt(&path, &mut response);
    // 路由组只是一个模型名，Fusion 决定这一轮真正用哪个模型；只有响应头知道答案。
    if report_turn_model {
        if let Some(model) = super::route_groups::response_model(response.headers()) {
            if let Some(notifier) = turn_notifier {
                notifier.notify_model(model).await;
            }
        }
    }
    if let Some(key) = count_key {
        runtime.token_counts.observe(key, &response);
    }
    log_forwarded(
        (original_bytes, final_bytes),
        started,
        response.status().as_u16(),
    );
    Ok(stream_response(response, permit, runtime.shutdown.clone()))
}

async fn prepare_body(
    runtime: &Arc<Runtime>,
    (headers, body): (&mut axum::http::HeaderMap, Spool),
    (path, token, scope, route): rewrite::RequestContext<'_>,
) -> Result<Output, GatewayError> {
    if matches!(path, "/v1/files" | "/anthropic/v1/files") {
        const MAX_FILE_DESCRIPTOR_BYTES: u64 = 4096;
        if !rewritable(headers) || body.len() > MAX_FILE_DESCRIPTOR_BYTES {
            return Err(GatewayError::input(
                "Files API accepts direct-upload metadata only",
            ));
        }
        return Ok(Output::Request(body));
    }
    if super::edit::is_multipart(path, headers) {
        return super::edit::prepare(runtime, body, (headers, token, scope))
            .await
            .map(Output::Request);
    }
    if path.ends_with("/images/edits") && !rewritable(headers) {
        return Err(GatewayError::input(
            "Image edits require uncompressed JSON or multipart",
        ));
    }
    if rewritable(headers) && body.len() > 0 {
        rewrite::prepare(runtime, body, (path, token, scope, route)).await
    } else {
        Ok(Output::Request(body))
    }
}

fn prepared_response(
    asset: super::assets::Asset,
    original_bytes: u64,
    started: Instant,
) -> Response {
    tracing::info!(target: "model_gateway", original_bytes,
        image_bytes = asset.size_bytes, elapsed_ms = started.elapsed().as_millis(),
        "local image upload prepared");
    axum::Json(asset).into_response()
}

fn log_forwarded(bytes: (u64, u64), started: Instant, status: u16) {
    let (original_bytes, final_bytes) = bytes;
    if final_bytes < original_bytes {
        tracing::info!(target: "model_gateway", original_bytes, final_bytes, status,
            elapsed_ms = started.elapsed().as_millis(), "local model request reduced before cloud forwarding");
    } else {
        tracing::debug!(target: "model_gateway", original_bytes, final_bytes, status,
            elapsed_ms = started.elapsed().as_millis(), "local model request forwarded");
    }
}

/// 只有真正产生回复的端点才回传实际模型；计数与压缩请求不代表这一轮用了什么模型。
fn reports_turn_model(path: &str) -> bool {
    let path = path.strip_prefix("/anthropic").unwrap_or(path);
    matches!(path, "/v1/responses" | "/v1/chat/completions" | "/v1/messages")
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

fn stream_response(
    response: reqwest::Response,
    permit: tokio::sync::OwnedSemaphorePermit,
    stop: tokio_util::sync::CancellationToken,
) -> Response {
    let status = response.status();
    let mut response_headers = headers::filtered(response.headers());
    // 仅在本机重试已经结束后通知 SDK，不影响网关内的余额刷新重试。
    if response
        .extensions()
        .get::<super::error_response::PointError>()
        .is_some_and(|error| error.0 == "points_balance_unavailable")
    {
        super::error_response::stop_sdk_retry(&mut response_headers);
    }
    let stream = response.bytes_stream();
    let guarded = stream::unfold(
        (Box::pin(stream), permit, stop),
        |(mut input, permit, stop)| async move {
            let next = tokio::select! { _ = stop.cancelled() => None, next = input.next() => next };
            next.map(|chunk| {
                (
                    chunk.map_err(|_| std::io::Error::other("Cloud model stream interrupted")),
                    (input, permit, stop),
                )
            })
        },
    );
    let mut output = Response::new(Body::from_stream(guarded));
    *output.status_mut() = status;
    *output.headers_mut() = response_headers;
    output
}
