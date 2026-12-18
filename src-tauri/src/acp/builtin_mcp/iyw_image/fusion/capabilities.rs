use serde_json::{json, Value};

use super::super::{inspection, ImageRequest, PreparedImage};
use crate::acp::builtin_mcp::iyw_image_models::{image_capabilities, image_dimensions};

pub(in crate::acp::builtin_mcp::iyw_image) fn validate(
    model: &Value,
    request: &ImageRequest,
    (kind, images): (&str, &[PreparedImage]),
) -> Result<(), rmcp::ErrorData> {
    let capabilities = image_capabilities(model);
    validate_operation(&capabilities[kind], request, images).inspect_err(|_| {
        tracing::warn!(
            kind,
            execution_status = "not_started",
            "[iyw-image] selected model rejected request"
        );
    })
}

pub(super) fn validate_operation(
    operation: &Value,
    request: &ImageRequest,
    images: &[PreparedImage],
) -> Result<(), rmcp::ErrorData> {
    super::artwork::validate_declaration(operation, &request.parameters)?;
    if inspection::eight_k_tier(&request.parameters) {
        validate_eight_k(&operation["parameters"])?;
    }
    for (key, value) in &request.parameters {
        if !value.is_null()
            && !matches!(
                key.as_str(),
                "model" | "prompt" | "mask" | "layer_count" | "layer_names"
            )
        {
            validate_parameter(&operation["parameters"][key], key, value)?;
        }
    }
    validate_limits(&operation["limits"], request, images)?;
    if images.iter().any(|image| image.role == "mask")
        || request
            .parameters
            .get("mask")
            .is_some_and(|value| !value.is_null())
    {
        validate_parameter(&operation["parameters"]["mask"], "mask", &json!(true))?;
    }
    Ok(())
}

fn validate_eight_k(parameters: &Value) -> Result<(), rmcp::ErrorData> {
    let size = &parameters["size"];
    // 固定尺寸与自定义规则是并集；高分辨率固定档可超出自定义边界。
    let fixed = size["sizes"].as_array();
    if fixed.is_some_and(|sizes| {
        sizes.iter().filter_map(Value::as_str).any(|value| {
            value == "8K" || image_dimensions(value).is_some_and(inspection::meets_uhd_floor)
        })
    }) {
        return Ok(());
    }
    let custom = &size["custom"];
    let max_edge = custom["max_edge"].as_u64();
    let max_pixels = custom["max_pixels"].as_u64();
    if max_edge.is_some_and(|edge| edge < inspection::UHD_8K_WIDTH)
        || max_pixels.is_some_and(|pixels| pixels < inspection::UHD_8K_PIXELS)
    {
        return Err(reject("resolution"));
    }
    Ok(())
}

pub(super) fn reject(field: &str) -> rmcp::ErrorData {
    rmcp::ErrorData::invalid_params(
        format!("Selected image model does not support the requested {field}; choose a compatible model_ref from list_iyw_image_models"),
        Some(json!({"code": "image_model_capability_unsupported", "field": field, "execution_status": "not_started", "retryable": false})),
    )
}

fn validate_parameter(rule: &Value, field: &str, value: &Value) -> Result<(), rmcp::ErrorData> {
    if rule.get("supported").and_then(Value::as_bool) == Some(false) {
        return Err(reject(field));
    }
    if let Some(values) = rule.get("values").and_then(Value::as_array) {
        if !values.contains(value) {
            return Err(reject(field));
        }
    }
    if let Some(number) = value.as_u64() {
        if !within(rule, "min", "max", number) {
            return Err(reject(field));
        }
    }
    if field == "size" && !valid_size(rule, value) {
        return Err(reject(field));
    }
    Ok(())
}

fn valid_size(rule: &Value, value: &Value) -> bool {
    let sizes = rule.get("sizes").and_then(Value::as_array);
    if sizes.is_some_and(|sizes| sizes.contains(value)) {
        return true;
    }
    let Some(custom) = rule.get("custom").filter(|value| value.is_object()) else {
        return sizes.is_none();
    };
    let Some((width, height)) = value.as_str().and_then(image_dimensions) else {
        return false;
    };
    let pixels = width.saturating_mul(height);
    let step = custom
        .get("step")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1);
    let ratio = width.max(height) as f64 / width.min(height) as f64;
    within(custom, "min_edge", "max_edge", width)
        && within(custom, "min_edge", "max_edge", height)
        && within(custom, "min_pixels", "max_pixels", pixels)
        && width % step == 0
        && height % step == 0
        && custom
            .get("max_aspect_ratio")
            .and_then(Value::as_f64)
            .is_none_or(|max| ratio <= max)
}

fn within(rule: &Value, min: &str, max: &str, number: u64) -> bool {
    rule.get(min)
        .and_then(Value::as_u64)
        .is_none_or(|min| number >= min)
        && rule
            .get(max)
            .and_then(Value::as_u64)
            .is_none_or(|max| number <= max)
}

fn limit(limits: &Value, key: &str, number: usize) -> Result<(), rmcp::ErrorData> {
    if limits
        .get(key)
        .and_then(Value::as_u64)
        .is_some_and(|max| number as u64 > max)
    {
        return Err(reject(key));
    }
    Ok(())
}

fn validate_limits(
    limits: &Value,
    request: &ImageRequest,
    images: &[PreparedImage],
) -> Result<(), rmcp::ErrorData> {
    let n = request
        .parameters
        .get("n")
        .and_then(Value::as_u64)
        .unwrap_or(1);
    limit(limits, "max_outputs", n as usize)?;
    let expanded = request
        .parameters
        .get("layer_count")
        .and_then(Value::as_u64)
        .map(|n| {
            let names = request
                .parameters
                .get("layer_names")
                .unwrap_or(&Value::Null);
            super::artwork::layer_prompt(request, n, names)
        });
    let prompt = expanded
        .as_deref()
        .or(request.prompt.as_deref())
        .unwrap_or_default();
    limit(limits, "max_prompt_chars", prompt.chars().count())?;
    let masks = images.iter().filter(|image| image.role == "mask").count();
    let parameter_mask =
        usize::from(masks == 0 && request.parameters.get("mask").is_some_and(|v| !v.is_null()));
    limit(limits, "max_masks", masks + parameter_mask)?;
    limit(limits, "max_images", images.len() - masks)?;
    for image in images {
        if let Some(byte_size) = image.byte_size {
            limit(limits, "max_input_bytes", byte_size)?;
            if image.role != "mask" {
                validate_format(limits, image)?;
            }
        }
    }
    Ok(())
}

fn validate_format(limits: &Value, image: &PreparedImage) -> Result<(), rmcp::ErrorData> {
    let Some(formats) = limits.get("input_formats").and_then(Value::as_array) else {
        return Ok(());
    };
    let format = image
        .mime_type
        .as_deref()
        .unwrap_or_default()
        .strip_prefix("image/")
        .unwrap_or_default();
    if !formats.iter().any(|value| value.as_str() == Some(format)) {
        return Err(reject("input_formats"));
    }
    Ok(())
}
