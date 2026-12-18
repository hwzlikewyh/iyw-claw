use serde_json::{json, Map, Value};

use super::super::{inspection, invalid, ImageRequest, PreparedImage};

const MAX_IMAGES: usize = 16;
const MAX_OUTPUT_COUNT: u64 = 10;
const MAX_COMPRESSION: u64 = 100;
const STRING_FIELDS: [&str; 12] = [
    "complexity",
    "quality",
    "size",
    "resolution",
    "background",
    "output_format",
    "response_format",
    "moderation",
    "input_fidelity",
    "style",
    "user",
    "mask",
];

pub(in crate::acp::builtin_mcp::iyw_image) fn validate(
    request: &ImageRequest,
    kind: &str,
    images: &[PreparedImage],
) -> Result<(), rmcp::ErrorData> {
    let parameters = &request.parameters;
    for field in STRING_FIELDS {
        if parameters.get(field).is_some_and(|value| {
            !value.is_null() && value.as_str().is_none_or(|text| text.trim().is_empty())
        }) {
            return Err(invalid(format!(
                "parameters.{field} must be a non-blank string"
            )));
        }
    }
    integer_range(parameters, "n", 1..=MAX_OUTPUT_COUNT)?;
    integer_range(parameters, "output_compression", 0..=MAX_COMPRESSION)?;
    validate_response_mode(parameters)?;
    validate_output(parameters)?;
    super::artwork::validate(parameters, kind, images)?;
    validate_resolution(parameters)?;
    if ["image", "images", "image[]"]
        .iter()
        .any(|key| parameters.contains_key(*key))
    {
        return Err(invalid(
            "Provide Fusion source images in images, not parameters.image/images",
        ));
    }
    if kind == "generate"
        && ["mask", "input_fidelity"]
            .iter()
            .any(|key| parameters.get(*key).is_some_and(|value| !value.is_null()))
    {
        return Err(invalid("mask and input_fidelity require type=edit"));
    }
    if kind == "edit" {
        let mask_count = images.iter().filter(|image| image.role == "mask").count();
        if mask_count > 1 || images.len() == mask_count || images.len() - mask_count > MAX_IMAGES {
            return Err(invalid(
                "edit accepts 1-16 source images and at most one mask",
            ));
        }
    }
    Ok(())
}

fn validate_resolution(parameters: &Map<String, Value>) -> Result<(), rmcp::ErrorData> {
    if !inspection::eight_k_tier(parameters) {
        return Ok(());
    }
    if inspection::requested_pixels(parameters)
        .is_some_and(|size| !inspection::meets_uhd_floor(size))
    {
        return Err(invalid(
            "Requested pixel dimensions are too small for the 8K tier",
        ));
    }
    let size = parameters
        .get("size")
        .and_then(Value::as_str)
        .map(str::trim);
    let resolution = parameters
        .get("resolution")
        .and_then(Value::as_str)
        .map(str::trim);
    if let (Some(size), Some(resolution)) = (size, resolution) {
        if size.to_ascii_uppercase().ends_with('K') && !size.eq_ignore_ascii_case(resolution) {
            return Err(invalid("Conflicting size and resolution tiers"));
        }
    }
    Ok(())
}

pub(super) fn integer_range(
    parameters: &Map<String, Value>,
    field: &str,
    range: std::ops::RangeInclusive<u64>,
) -> Result<(), rmcp::ErrorData> {
    if let Some(value) = parameters.get(field).filter(|value| !value.is_null()) {
        if !value.as_u64().is_some_and(|value| range.contains(&value)) {
            return Err(invalid(format!(
                "parameters.{field} must be an integer in {range:?}"
            )));
        }
    }
    Ok(())
}

fn validate_response_mode(parameters: &Map<String, Value>) -> Result<(), rmcp::ErrorData> {
    if parameters
        .get("stream")
        .is_some_and(|value| !value.is_null() && value != &Value::Bool(false))
    {
        return Err(invalid("Fusion Images relay supports complete JSON responses only; stream must be false or omitted"));
    }
    integer_range(parameters, "partial_images", 0..=0)
}

fn validate_output(parameters: &Map<String, Value>) -> Result<(), rmcp::ErrorData> {
    let format = parameters
        .get("output_format")
        .and_then(Value::as_str)
        .unwrap_or("png");
    if parameters.get("background").and_then(Value::as_str) == Some("transparent")
        && !matches!(format, "png" | "webp")
    {
        return Err(invalid(
            "transparent background requires png or webp output",
        ));
    }
    if parameters
        .get("output_compression")
        .is_some_and(|value| !value.is_null())
        && !matches!(format, "jpeg" | "webp")
    {
        return Err(invalid(
            "output_compression requires explicit output_format=jpeg or webp",
        ));
    }
    Ok(())
}

pub(in crate::acp::builtin_mcp) fn schema() -> Value {
    json!({
        "quality": {"type": ["string", "null"], "description": "generate/edit: low, medium, high or auto for compatible image models; legacy models may use standard/hd. Model-specific support comes from its contract; no default is forced."},
        "resolution": {"type": ["string", "null"], "description": "Use a tier such as 1K, 2K, 4K or 8K only when documented for this model and operation. Use size for explicit dimensions. Never downgrade in a fallback. Other operations retain their own options, including standard for model-scene/background."},
        "size": {"type": ["string", "null"], "description": "generate/edit: auto or exact WIDTHxHEIGHT. Some models use named values such as 8K listed in their image_capabilities. A tier does not specify exact pixels. Preserve size and resolution in fallbacks. Check actual returned dimensions before describing the output as 8K."},
        "n": {"type": ["integer", "null"], "minimum": 1, "maximum": MAX_OUTPUT_COUNT, "description": "Single generate/edit upstream output count, if supported. For independent tasks use requests; for repeated executions use count. n cannot be combined with count, requests or fallbacks."},
        "background": {"type": ["string", "null"], "description": "generate/edit: transparent, opaque or auto where supported. Transparency requires png/webp and a model supporting it."},
        "output_format": {"type": ["string", "null"], "description": "PNG/JPEG/WebP for ordinary results. Omit model to match gif or svg automatically, or lock a compatible model_ref. SVG may include groups or a separate PNG preview."},
        "frame_count":{"type":["integer","null"],"minimum":2,"maximum":16,"description":"Native animated GIF only. Omit when using the model default. Never use n for frames."},
        "frame_duration_ms":{"type":["integer","null"],"minimum":10,"maximum":655350,"description":"Delay per frame in milliseconds for GIF output or assemble-gif. GIF timing has 10 ms precision."},
        "complexity":{"type":["string","null"],"description":"Image planning effort for a compatible model, per image_capabilities."},
        "layer_count":{"type":["integer","null"],"minimum":2,"maximum":16,"description":"For edit with one image and declared layer_decomposition only. Count includes background. The host maps to the declared interface. Keep every layer registered on one canvas, use n=1 or omit n."},
        "layer_names":{"type":["array","null"],"items":{"type":"string","minLength":1,"maxLength":80},"description":"Optional ordered short labels, bottom to top including background, for layer_count. The host uses them in the prompt and preview, never as an upstream parameter."},
        "output_compression": {"type": ["integer", "null"], "minimum": 0, "maximum": MAX_COMPRESSION, "description": "generate/edit: 0-100, only with explicit jpeg/webp output."},
        "response_format": {"type": ["string", "null"], "description": "url or b64_json only when the selected model supports this parameter. Distinct from output_format. Do not force it on models that return Base64 by default."},
        "moderation": {"type": ["string", "null"], "description": "Generation filtering level auto or low where supported; edit support requires its channel contract."},
        "input_fidelity": {"type": ["string", "null"], "description": "edit only: high or low for models supporting this option. Do not assume all editing models accept it."},
        "style": {"type": ["string", "null"], "description": "Generation style vivid or natural for models supporting it; not a universal GPT Image option."},
        "user": {"type": ["string", "null"], "description": "Optional opaque end-user identifier. Do not send personal information or authentication credentials."},
        "stream": {"type": ["boolean", "null"], "enum": [false, null], "description": "Only false or null accepted: the current Fusion Images relay returns complete JSON, not SSE."},
        "partial_images": {"type": ["integer", "null"], "minimum": 0, "maximum": 0, "description": "Only omitted/null/0: partial image streaming is unavailable in the current relay."}
    })
}
