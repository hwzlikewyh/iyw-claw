use std::path::PathBuf;

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;

use super::{
    error::GatewayError,
    image_fallback::{self, RejectedImage},
    limits,
    retry::CloudRequest,
    spool::{Spool, UploadBody},
    spool_budget::SpoolWriter,
    Runtime,
};
use crate::acp::{agent_image_input::access, capability_policy};

mod tool_source;

const MAX_RECOVERY_BODY_BYTES: u64 = 64 * 1024 * 1024;

pub(super) async fn recover(
    runtime: &Runtime,
    request: CloudRequest<'_>,
    (response, body, location): (reqwest::Response, UploadBody, RejectedImage),
) -> Result<reqwest::Response, GatewayError> {
    if request.retry_turn.is_none() || request.content_length > MAX_RECOVERY_BODY_BYTES {
        return Ok(response);
    }
    let Ok(monitor) = capability_policy::monitor_file_upload(None).await else {
        tracing::warn!(target: "model_gateway", "session image recovery lacks upload permission");
        return Ok(response);
    };
    let recovery = image_fallback::retry_original(runtime, request, (response, body, location));
    match monitor.run_until_revoked(recovery).await {
        Ok(Err(error)) if error.status.is_server_error() => Err(GatewayError {
            code: "image_recovery_unconfirmed",
            ..error
        }),
        Ok(result) => result,
        Err(_) => Err(GatewayError {
            status: axum::http::StatusCode::FORBIDDEN,
            code: "image_access_denied",
            message: "File upload permission revoked during image recovery",
        }),
    }
}

pub(super) async fn prepare(
    runtime: &Runtime,
    request: &CloudRequest<'_>,
    (mut value, location): (Value, RejectedImage),
) -> Result<Option<Spool>, GatewayError> {
    let Some(slot) = location.slot(&mut value) else {
        return Ok(None);
    };
    let Some(id) = managed_reference(slot).map(str::to_owned) else {
        return Ok(None);
    };
    let Some(turn) = request.retry_turn.as_ref() else {
        return Ok(None);
    };
    let Some((scope, session)) = turn.image_scope().await else {
        return Ok(None);
    };
    let Ok(directory) = runtime.connections.agent_image_data_dir() else {
        return Ok(None);
    };
    let Ok(roots) = access::recovery_roots(directory, scope).await else {
        return Ok(None);
    };
    super::work::blocking(runtime, move || {
        match find_original(roots, &session, &id) {
            Ok(original) => replace_original(value, &id, original),
            Err(reason) => {
                tracing::warn!(target: "model_gateway", reason, "no verified session image for recovery");
                Ok(None)
            }
        }
    })
    .await
}

fn find_original(
    (roots, chat): (Vec<PathBuf>, Option<PathBuf>),
    session: &str,
    id: &str,
) -> Result<(&'static str, Vec<u8>), &'static str> {
    let (digest, mime) = super::transport::image_identity(id).ok_or("invalid_image_id")?;
    let (source, bytes) = match find_attachment(roots, digest) {
        Some(bytes) => ("attachment", bytes),
        None => {
            let chat = chat.as_deref().ok_or("no_managed_chat_directory")?;
            (
                "view_image",
                tool_source::read(chat, session, (id, digest))?,
            )
        }
    };
    if super::media::detect_mime(&bytes) != Some(mime) {
        return Err("image_mime_mismatch");
    }
    tracing::info!(target: "model_gateway", source, image_bytes = bytes.len(),
        "verified session image for recovery");
    Ok((mime, bytes))
}

fn find_attachment(roots: Vec<PathBuf>, digest: &str) -> Option<Vec<u8>> {
    let mut remaining = limits::MAX_BODY_BYTES;
    let mut inspected = 0;
    for root in roots {
        if !root.canonicalize().is_ok_and(|canonical| canonical == root) {
            continue;
        }
        let entries = walkdir::WalkDir::new(&root)
            .min_depth(2)
            .max_depth(2)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_file());
        for entry in entries {
            inspected += 1;
            if inspected > limits::MAX_IMAGES {
                return None;
            }
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.len() > limits::MAX_IMAGE_BYTES {
                continue;
            }
            remaining = remaining.checked_sub(metadata.len())?;
            if let Some(bytes) =
                crate::commands::chat_image::read_candidate(entry.path(), &root, Some(digest))
            {
                return Some(bytes);
            }
        }
    }
    None
}

fn replace_original(
    mut value: Value,
    id: &str,
    (mime, bytes): (&str, Vec<u8>),
) -> Result<Option<Spool>, GatewayError> {
    let Some(input) = value.get_mut("input").and_then(Value::as_array_mut) else {
        return Ok(None);
    };
    let mut url = format!("data:{mime};base64,");
    STANDARD.encode_string(&bytes, &mut url);
    let mut remaining = limits::MAX_IMAGE_BYTES;
    for item in input {
        for part in image_parts(item).filter(|part| managed_reference(part) == Some(id)) {
            let Some(next) = remaining.checked_sub(bytes.len() as u64) else {
                return Ok(None);
            };
            remaining = next;
            if let Some(slot) = part.as_object_mut() {
                slot.remove("file_id");
                slot.insert("image_url".into(), Value::String(url.clone()));
            }
        }
    }
    if remaining == limits::MAX_IMAGE_BYTES {
        return Ok(None);
    }
    let mut output = SpoolWriter::new()?;
    serde_json::to_writer(&mut output, &value)
        .map_err(|_| GatewayError::unavailable("Could not encode session image request"))?;
    if output.size > MAX_RECOVERY_BODY_BYTES {
        return Ok(None);
    }
    Spool::from_file(output).map(Some)
}

fn image_parts(item: &mut Value) -> impl Iterator<Item = &mut Value> {
    let field = match item["type"].as_str() {
        Some("function_call_output" | "custom_tool_call_output") => Some("output"),
        _ if item["role"] == "user" => Some("content"),
        _ => None,
    };
    field
        .and_then(|name| item.get_mut(name))
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
}

fn managed_reference(part: &Value) -> Option<&str> {
    if part["type"] != "input_image" {
        return None;
    }
    match (part.get("file_id"), part.get("image_url")) {
        (Some(file), None) => file.as_str(),
        (None, Some(url)) => url.as_str()?.strip_prefix("iyw-image:"),
        _ => None,
    }
}
