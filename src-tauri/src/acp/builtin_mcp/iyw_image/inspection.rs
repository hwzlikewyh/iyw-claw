use std::time::Duration;

use futures_util::{stream, StreamExt};
use serde_json::{json, Map, Value};

use super::{
    limits::MAX_CONCURRENT_EXECUTIONS, result::is_layer_operation, ImageExecution, ImageResult,
    IywGatewayService,
};
use crate::acp::builtin_mcp::iyw_image_models::image_dimensions;

const HEADER_BYTES: usize = 64 * 1024;
const INSPECTION_TIMEOUT: Duration = Duration::from_secs(8);
pub(super) const UHD_8K_WIDTH: u64 = 7680;
pub(super) const UHD_8K_PIXELS: u64 = UHD_8K_WIDTH * 4320;
const MIN_LAYERS: usize = 2;

pub(super) fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

pub(super) async fn check(
    service: &IywGatewayService,
    execution: ImageExecution<'_>,
    result: &mut ImageResult,
) {
    if !matches!(result.status.as_str(), "succeeded" | "partial") {
        return;
    }
    let parameters = &execution.request.parameters;
    let native_count = parameters.get("layer_count").and_then(Value::as_u64);
    let layered = is_layer_operation(execution.kind) || result.metadata["layer_order"].is_string();
    if layered {
        describe_layers(result, parameters, native_count);
    } else if matches!(execution.kind, "generate" | "edit") {
        describe_format(result, parameters);
    }
    let size = requested_pixels(parameters);
    let named = eight_k_tier(parameters);
    let fusion = matches!(execution.kind, "generate" | "edit");
    if !layered && !(fusion && (named || size.is_some_and(|(w, h)| w.max(h) >= UHD_8K_WIDTH))) {
        return;
    }
    let measured = measure_all(service, &result.images).await;
    result.metadata["output_dimensions"] = json!(measured);
    if let Some(code) = mismatch(&measured, layered, (size, named)) {
        mark_partial(result, code);
    }
}

fn describe_layers(result: &mut ImageResult, params: &Map<String, Value>, count: Option<u64>) {
    if !result.metadata["layer_order"].is_string() {
        result.metadata["layer_order"] = json!("returned");
    }
    let Some(count) = count else { return };
    result.metadata["layer_count"] = json!(count);
    if result.images.len() as u64 != count {
        mark_partial(result, "layer_count_mismatch");
        return;
    }
    if let Some(names) = params.get("layer_names") {
        result.metadata["layer_names"] = names.clone()
    }
}

fn describe_format(result: &mut ImageResult, params: &Map<String, Value>) {
    let Some(format @ ("gif" | "svg")) = params.get("output_format").and_then(Value::as_str) else {
        return;
    };
    result.metadata["output_format"] = json!(format);
    if format == "gif" {
        let expected = params.get("frame_count").and_then(Value::as_u64);
        if let Some(n) = expected {
            result.metadata["frame_count"] = json!(n)
        }
        if let Some(frames) = result.metadata["output_frame_counts"].as_array() {
            if frames
                .iter()
                .filter_map(Value::as_u64)
                .any(|n| n < 2 || expected.is_some_and(|wanted| n != wanted))
            {
                mark_partial(result, "gif_frame_count_mismatch");
            }
        }
    }
    let Some(formats) = result.metadata["output_formats"].as_array() else {
        return;
    };
    if !formats.is_empty() && formats.iter().all(|v| v.is_string() && v != format) {
        mark_partial(result, "output_format_mismatch");
    }
}

fn mismatch(
    measured: &[Option<(u32, u32)>],
    layered: bool,
    (size, named): (Option<(u64, u64)>, bool),
) -> Option<&'static str> {
    let mut known = measured.iter().flatten().copied();
    if layered {
        if measured.len() < MIN_LAYERS {
            return Some("incomplete_layer_output");
        }
        let first = known.next()?;
        if known.any(|d| d != first) {
            return Some("layer_canvas_mismatch");
        }
        known = measured.iter().flatten().copied();
    }
    known
        .any(|(w, h)| {
            let actual = (u64::from(w), u64::from(h));
            size.is_some_and(|expected| expected != actual) || named && !meets_uhd_floor(actual)
        })
        .then_some("output_resolution_mismatch")
}

pub(super) fn requested_pixels(parameters: &Map<String, Value>) -> Option<(u64, u64)> {
    parameters
        .get("size")
        .and_then(Value::as_str)
        .and_then(image_dimensions)
}

pub(super) fn eight_k_tier(parameters: &Map<String, Value>) -> bool {
    ["resolution", "size"].iter().any(|key| {
        parameters
            .get(*key)
            .and_then(Value::as_str)
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("8K"))
    })
}

// 8K 档因画幅而异，只筛出明显偏小的输出。指定宽高时另做精确匹配。
pub(super) fn meets_uhd_floor((w, h): (u64, u64)) -> bool {
    w.max(h) >= UHD_8K_WIDTH && w.saturating_mul(h) >= UHD_8K_PIXELS
}

fn mark_partial(result: &mut ImageResult, code: &str) {
    tracing::warn!(
        code,
        outputs = result.images.len(),
        "[iyw-image] output requirements not met"
    );
    result.status = "partial".into();
    result.metadata["status"] = json!("partial");
    let error = json!({"code":code, "retryable":false, "message":"Keep the outputs and check their order and dimensions. Do not automatically resubmit."});
    match result.metadata["output_errors"].as_array_mut() {
        Some(errors) => errors.push(error),
        None => result.metadata["output_errors"] = json!([error]),
    }
}

async fn measure_all(service: &IywGatewayService, urls: &[String]) -> Vec<Option<(u32, u32)>> {
    let deadline = tokio::time::Instant::now() + INSPECTION_TIMEOUT;
    let pending = urls
        .iter()
        .map(|url| {
            Box::pin(async move {
                tokio::time::timeout_at(deadline, probe(service, url))
                    .await
                    .ok()
                    .flatten()
            })
        })
        .collect::<Vec<_>>();
    let probes = stream::iter(pending)
        .buffered(MAX_CONCURRENT_EXECUTIONS)
        .collect::<Vec<_>>();
    let operation = service.image_io("output_dimensions", async { Ok(probes.await) });
    operation.await.unwrap_or_else(|_| vec![None; urls.len()])
}

// 仅检查文件头。未能确认尺寸时保留原结果，不重新生图或下载整张大图。
async fn probe(service: &IywGatewayService, source: &str) -> Option<(u32, u32)> {
    let _permit = service
        .image_context
        .as_ref()?
        .inputs
        .acquire()
        .await
        .ok()?;
    let url = reqwest::Url::parse(source).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let client = crate::remote_image::network::validated_client(&url)
        .await
        .ok()?;
    let mut response = client
        .get(url)
        .header(
            reqwest::header::RANGE,
            format!("bytes=0-{}", HEADER_BYTES - 1),
        )
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    while bytes.len() < HEADER_BYTES {
        let Some(chunk) = response.chunk().await.ok()? else {
            break;
        };
        bytes.extend_from_slice(&chunk[..chunk.len().min(HEADER_BYTES - bytes.len())]);
    }
    dimensions(&bytes)
}
