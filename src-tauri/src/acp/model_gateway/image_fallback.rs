//! 上游明确拒绝下载图片时，用同一份原图替换被拒绝的输入块。
use std::sync::{Arc, LazyLock};

use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::StreamExt;
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::time::Instant;

use super::{
    assets::Asset,
    error::GatewayError,
    file_upload::FileTransfer,
    limits,
    retry::CloudRequest,
    spool::{Spool, UploadBody},
    spool_budget::SpoolWriter,
    transport::resource_url,
    Runtime,
};

#[derive(Clone, Copy)]
pub(super) struct RejectedImage {
    index: usize,
    field: &'static str,
    part: usize,
    session_deadline: Option<Instant>,
}

impl RejectedImage {
    pub(super) fn parse(value: &Value, session_deadline: Option<Instant>) -> Option<Self> {
        static LOCATION: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)^input\[([0-9]+)\]\.(content|output)\[([0-9]+)\]\s*:\s*")
                .expect("valid image error location")
        });
        let error = &value["error"];
        let message = error["message"].as_str()?.trim_start();
        let parts = LOCATION.captures(message)?;
        let reason = &message[parts.get(0)?.end()..];
        if session_deadline.is_some() {
            if error["type"] != "relay_error"
                || error["code"] != "image_resource_unavailable"
                || reason != "stored input image is unavailable"
            {
                return None;
            }
        } else if error["code"] != "invalid_request_error"
            || !reason
                .to_ascii_lowercase()
                .starts_with("failed to download image from ")
        {
            return None;
        }
        let field = if parts[2].eq_ignore_ascii_case("output") {
            "output"
        } else {
            "content"
        };
        Some(Self {
            index: parts[1].parse().ok()?,
            field,
            part: parts[3].parse().ok()?,
            session_deadline,
        })
    }

    pub(super) fn slot<'a>(&self, value: &'a mut Value) -> Option<&'a mut Value> {
        let item = value.get_mut("input")?.get_mut(self.index)?;
        let eligible = match self.field {
            "output" => matches!(
                item["type"].as_str(),
                Some("function_call_output" | "custom_tool_call_output")
            ),
            _ => item["role"] == "user",
        };
        let slot = item.get_mut(self.field)?.get_mut(self.part)?;
        (eligible && slot["type"] == "input_image").then_some(slot)
    }
}

pub(super) async fn recover(
    runtime: &Arc<Runtime>,
    request: CloudRequest<'_>,
    (response, body, location): (reqwest::Response, UploadBody, RejectedImage),
) -> Result<reqwest::Response, GatewayError> {
    if request.headers.contains_key("idempotency-key")
        || !super::forward::rewritable(&request.headers)
    {
        return Ok(response);
    }
    if location.session_deadline.is_some() {
        return super::session_image::recover(runtime, request, (response, body, location)).await;
    }
    retry_original(runtime, request, (response, body, location)).await
}

pub(super) async fn retry_original(
    runtime: &Runtime,
    request: CloudRequest<'_>,
    (response, body, location): (reqwest::Response, UploadBody, RejectedImage),
) -> Result<reqwest::Response, GatewayError> {
    let prepare = prepare(runtime, &request, (body, location));
    let limit = Instant::now() + limits::PREPARE_TIMEOUT;
    let until = location.session_deadline.unwrap_or(limit).min(limit);
    let prepared = match tokio::time::timeout_at(until, prepare).await {
        Ok(Ok(Some(prepared))) => prepared,
        Ok(Ok(None)) => return Ok(response),
        Ok(Err(error)) if matches!(error.status.as_u16(), 401 | 403 | 409) => return Err(error),
        outcome => {
            let code = match outcome {
                Ok(Err(error)) => error.code,
                _ => "image_recovery_timeout",
            };
            tracing::warn!(target: "model_gateway", code, input_index = location.index,
                part_index = location.part, "local image recovery unavailable");
            return Ok(response);
        }
    };
    send_original(request, (response, prepared), location).await
}

async fn send_original(
    mut request: CloudRequest<'_>,
    (response, prepared): (reqwest::Response, Spool),
    location: RejectedImage,
) -> Result<reqwest::Response, GatewayError> {
    request.scope.check(request.token)?;
    if let Some(turn) = &request.retry_turn {
        if !turn.active().await {
            return Ok(response);
        }
    }
    let deadline = location
        .session_deadline
        .unwrap_or_else(|| Instant::now() + limits::HEADER_TIMEOUT);
    if Instant::now() >= deadline {
        return Ok(response);
    }
    request.content_length = prepared.len();
    tracing::info!(target: "model_gateway", input_index = location.index, field = location.field,
        part_index = location.part, "retrying rejected image with verified original bytes");
    let mut recovered = request
        .send_recovered(prepared.into_upload(), deadline)
        .await?;
    if location.session_deadline.is_some() && !recovered.status().is_success() {
        super::error_response::stop_sdk_retry(recovered.headers_mut());
    }
    // 内联传输本身超过上限或不受支持时，保留原始图片位置。其他错误原样返回。
    if matches!(recovered.status().as_u16(), 413 | 415) {
        tracing::warn!(target: "model_gateway", status = recovered.status().as_u16(),
            input_index = location.index, part_index = location.part,
            "verified image retry rejected; preserving original image location");
        return Ok(response);
    }
    Ok(recovered)
}

async fn prepare(
    runtime: &Runtime,
    request: &CloudRequest<'_>,
    (body, location): (UploadBody, RejectedImage),
) -> Result<Option<Spool>, GatewayError> {
    let _permit = runtime
        .images
        .acquire()
        .await
        .map_err(|_| GatewayError::unavailable("Image queue closed"))?;
    request.scope.check(request.token)?;
    let snapshot = body.snapshot().await?;
    let mut value: Value = super::work::blocking(runtime, move || {
        serde_json::from_reader(snapshot.reader()?)
            .map_err(|_| GatewayError::input("Invalid image request JSON"))
    })
    .await?;
    if !value["previous_response_id"].is_null() || value["background"] == true {
        return Ok(None);
    }
    if location.session_deadline.is_some() {
        return super::session_image::prepare(runtime, request, (value, location)).await;
    }
    let Some(slot) = location.slot(&mut value) else {
        return Ok(None);
    };
    let Some((id, expected_url)) = managed_id(runtime, slot) else {
        return Ok(None);
    };
    let Some((asset, bytes)) = load_original(runtime, request, (&id, expected_url)).await? else {
        return Ok(None);
    };
    super::work::blocking(runtime, move || {
        let slot = location
            .slot(&mut value)
            .and_then(Value::as_object_mut)
            .ok_or_else(|| GatewayError::input("Invalid rejected image location"))?;
        slot.remove("file_id");
        let mut url = format!("data:{};base64,", asset.mime_type);
        STANDARD.encode_string(bytes, &mut url);
        slot.insert("image_url".into(), Value::String(url));
        let mut output = SpoolWriter::new()?;
        serde_json::to_writer(&mut output, &value)
            .map_err(|_| GatewayError::unavailable("Could not encode recovered image request"))?;
        Spool::from_file(output).map(Some)
    })
    .await
}

async fn load_original(
    runtime: &Runtime,
    request: &CloudRequest<'_>,
    (id, expected_url): (&str, Option<reqwest::Url>),
) -> Result<Option<(Asset, Vec<u8>)>, GatewayError> {
    let api_url = super::target::resolve(&runtime.upstream, "/v1/files")?;
    let file = FileTransfer {
        client: &runtime.client,
        api_url: &api_url,
        token: request.token,
        scope: request.scope,
    }
    .resolve(id)
    .await?;
    let asset = Asset::from(file.clone());
    if !super::transport::valid_asset(&asset) {
        return Ok(None);
    }
    if let Some(expected) = expected_url {
        if resource_url(&asset.image_url) != Some(expected) {
            return Ok(None);
        }
    }
    request.scope.check(request.token)?;
    let response = super::file_fallback_store::open_download(runtime, &file).await?;
    let bytes = original_bytes(request, &asset, response).await?;
    Ok(Some((asset, bytes)))
}

fn managed_id(runtime: &Runtime, slot: &Value) -> Option<(String, Option<reqwest::Url>)> {
    match (slot.get("file_id"), slot.get("image_url")) {
        (Some(id), None) => id
            .as_str()
            .filter(|id| id.starts_with("iyw-image-v1-"))
            .map(|id| (id.to_owned(), None)),
        (None, Some(url)) => {
            let url = url.as_str()?;
            if let Some(id) = url
                .strip_prefix("iyw-image:")
                .filter(|id| id.starts_with("iyw-image-v1-"))
            {
                return Some((id.to_owned(), None));
            }
            if let Some(id) = runtime.cache.image_id_for_url(url) {
                return Some((id, None));
            }
            // 恢复旧会话时缓存可能为空。只用路径推导候选 ID，随后与登记地址核对。
            let url = resource_url(url)?;
            let (_, path) = url.path().rsplit_once("/conversation-images/v1/")?;
            let (scope, file) = path.split_once('/')?;
            let (digest, extension) = file.split_once('.')?;
            if ![scope, digest]
                .iter()
                .all(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                || !matches!(extension, "png" | "jpg" | "webp" | "gif")
            {
                return None;
            }
            Some((format!("iyw-image-v1-{scope}.{file}"), Some(url)))
        }
        _ => None,
    }
}

async fn original_bytes(
    request: &CloudRequest<'_>,
    asset: &Asset,
    response: reqwest::Response,
) -> Result<Vec<u8>, GatewayError> {
    let mut bytes = Vec::with_capacity(asset.size_bytes as usize);
    let mut digest = Sha256::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(GatewayError::cloud)?;
        request.scope.check(request.token)?;
        if bytes.len().saturating_add(chunk.len()) as u64 > asset.size_bytes {
            return Err(GatewayError::input("Image exceeds its registered size"));
        }
        digest.update(&chunk);
        bytes.extend_from_slice(&chunk);
    }
    if bytes.len() as u64 != asset.size_bytes
        || format!("{:x}", digest.finalize()) != asset.sha256
        || super::media::detect_mime(&bytes) != Some(asset.mime_type.as_str())
    {
        return Err(GatewayError::unavailable(
            "Original image failed integrity verification",
        ));
    }
    Ok(bytes)
}
