//! 历史受管引用先校验归属，不能把旧空间的资源自动转移给当前空间。
use futures_util::StreamExt;
use serde_json::{json, Value};

use super::{auth::AccountScope, error::GatewayError, json_scan::Scan, target, Runtime};

const MAX_REPLY_BYTES: usize = 16 * 1024;

pub(super) async fn validate(
    runtime: &Runtime,
    scan: &Scan,
    (token, scope): (&str, AccountScope),
) -> Result<(), GatewayError> {
    scope.check(token)?;
    let ids = pending_references(runtime, scan, scope);
    if ids.is_empty() {
        return Ok(());
    }
    let url = target::resolve(&runtime.upstream, "/v1/images/input/prepare")?;
    let response = runtime
        .client
        .post(url)
        .header("token", token)
        .timeout(super::limits::PREPARE_TIMEOUT)
        .json(&json!({"operation":"transport", "model":scan.model,
            "endpoint":"responses", "image_ids":ids}))
        .send()
        .await
        .map_err(GatewayError::cloud)?;
    let request_id = response
        .headers()
        .get("x-request-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<uuid::Uuid>().ok());
    let result = validate_response(response).await;
    scope.check(token)?;
    if let Err(error) = result {
        tracing::warn!(target: "model_gateway", code = error.code, image_count = ids.len(),
            request_id = request_id.as_ref().map(tracing::field::display),
            "historical image references rejected before model execution");
        return Err(error);
    }
    runtime.cache.remember_authorized(scope, &ids);
    tracing::debug!(target: "model_gateway", image_count = ids.len(),
        "historical image references authorized for current account");
    Ok(())
}

fn pending_references(runtime: &Runtime, scan: &Scan, scope: AccountScope) -> Vec<String> {
    let mut ids = Vec::new();
    for id in scan
        .images
        .iter()
        .filter_map(|image| image.managed_id.as_ref())
    {
        if !runtime.cache.owns(scope, id) && !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids
}

async fn validate_response(response: reqwest::Response) -> Result<(), GatewayError> {
    let status = response.status();
    let mut stream = response.bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(GatewayError::cloud)?;
        if bytes.len().saturating_add(chunk.len()) > MAX_REPLY_BYTES {
            return Err(GatewayError::unavailable(
                "Image authorization response exceeds limit",
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| GatewayError::unavailable("Image authorization response is invalid"))?;
    if status.is_success() && value.get("url_transport").is_some_and(Value::is_boolean) {
        return Ok(());
    }
    if status == reqwest::StatusCode::FORBIDDEN
        && value.pointer("/error/code").and_then(Value::as_str) == Some("image_access_denied")
    {
        return Err(GatewayError {
            status, code: "image_access_denied",
            message: "Image resource does not belong to the current user; select the original image in this workspace",
        });
    }
    Err(GatewayError {
        status: if status.is_success() {
            reqwest::StatusCode::BAD_GATEWAY
        } else {
            status
        },
        code: "image_authorization_unavailable",
        message: "Image ownership could not be verified; please retry",
    })
}
