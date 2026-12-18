use serde_json::{json, Map, Value};

use super::super::invalid;
use super::{
    capabilities::reject, parameters::integer_range, ImageRequest, IywGatewayService, PreparedImage,
};
use crate::acp::builtin_mcp::iyw_image_models::{image_capabilities, load_catalog, model_ref};

const MAX_LABEL_CHARS: usize = 80;
const MAX_LAYERS: u64 = 16;
const MAX_GIF_FRAMES: u64 = 16;
const MAX_FRAME_MS: u64 = 655_350;
const RESERVED_LAYER_PARAMS: &[&str] = &["layers", "num_layers", "layer_decomposition"];

pub(super) fn validate(
    params: &Map<String, Value>,
    kind: &str,
    images: &[PreparedImage],
) -> Result<(), rmcp::ErrorData> {
    let supplied = |key: &str| params.get(key).is_some_and(|v| !v.is_null());
    let format = params.get("output_format").and_then(Value::as_str);
    let gif = format == Some("gif");
    let vector = format == Some("svg");
    let layered = supplied("layer_count");
    if RESERVED_LAYER_PARAMS
        .iter()
        .any(|key| params.contains_key(*key))
    {
        return Err(invalid(
            "Use layer_count with a declared layer_decomposition; do not send raw layer parameters",
        ));
    }
    if !layered && supplied("layer_names") {
        return Err(invalid("layer_names requires layer_count"));
    }
    validate_frames(params, gif)?;
    if vector || layered {
        integer_range(params, "n", 1..=1)?;
    }
    let mask = supplied("mask") || images.iter().any(|image| image.role == "mask");
    if gif && mask {
        return Err(invalid("GIF output does not accept a mask"));
    }
    if vector && supplied("prompt_rewriter") {
        return Err(invalid("SVG output does not accept prompt_rewriter"));
    }
    if layered {
        validate_layers(params, kind == "edit" && !mask && images.len() == 1)?;
    }
    Ok(())
}

fn validate_frames(params: &Map<String, Value>, gif: bool) -> Result<(), rmcp::ErrorData> {
    if !gif
        && ["frame_count", "frame_duration_ms"]
            .iter()
            .any(|key| params.get(*key).is_some_and(|v| !v.is_null()))
    {
        return Err(invalid("GIF frame parameters require output_format=gif"));
    }
    integer_range(params, "frame_count", 2..=MAX_GIF_FRAMES)?;
    integer_range(params, "frame_duration_ms", 10..=MAX_FRAME_MS)
}

fn validate_layers(params: &Map<String, Value>, valid_input: bool) -> Result<(), rmcp::ErrorData> {
    if !valid_input {
        return Err(invalid(
            "Native layer decomposition requires type=edit with one source and no mask",
        ));
    }
    integer_range(params, "layer_count", 2..=MAX_LAYERS)?;
    if params
        .get("output_format")
        .is_some_and(|v| !v.is_null() && v != "png")
        || params
            .get("background")
            .is_some_and(|v| !v.is_null() && v != "auto")
    {
        return Err(invalid(
            "Layer decomposition needs PNG and an automatic background to preserve the base layer",
        ));
    }
    let Some(names) = params.get("layer_names").filter(|v| !v.is_null()) else {
        return Ok(());
    };
    let count = params["layer_count"].as_u64().unwrap_or_default() as usize;
    let Some(labels) = names.as_array().filter(|items| items.len() == count) else {
        return Err(invalid(
            "layer_names must contain one label per layer, bottom to top",
        ));
    };
    if labels.iter().any(|v| !v.as_str().is_some_and(valid_name)) {
        return Err(invalid(
            "layer_names must be short, non-blank, single-line labels",
        ));
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= MAX_LABEL_CHARS
        && !name.chars().any(char::is_control)
}

pub(super) fn validate_declaration(
    operation: &Value,
    params: &Map<String, Value>,
) -> Result<(), rmcp::ErrorData> {
    let format = params.get("output_format").and_then(Value::as_str);
    if let Some(value @ ("gif" | "svg")) = format {
        let supported = operation["parameters"]["output_format"]["values"].as_array();
        if !supported.is_some_and(|values| values.iter().any(|entry| entry == value)) {
            return Err(reject("output_format"));
        }
    }
    for key in ["frame_count", "frame_duration_ms"] {
        if params.get(key).is_some_and(|v| !v.is_null())
            && !operation["parameters"][key].is_object()
        {
            return Err(reject(key));
        }
    }
    if let Some(n) = params.get("layer_count").and_then(Value::as_u64) {
        let rule = &operation["layer_decomposition"];
        let min = rule["min_layers"].as_u64().unwrap_or(u64::MAX);
        let max = rule["max_layers"].as_u64().unwrap_or_default();
        if !(min..=max).contains(&n) {
            return Err(reject("layer_decomposition"));
        }
    }
    Ok(())
}

pub(super) async fn prepare_layers(
    service: &IywGatewayService,
    request: &ImageRequest,
    payload: &mut Value,
) -> Result<Option<String>, rmcp::ErrorData> {
    let Some(n) = request
        .parameters
        .get("layer_count")
        .and_then(Value::as_u64)
    else {
        return Ok(None);
    };
    let reference = super::requested_model(&request.parameters)?
        .ok_or_else(|| reject("layer_decomposition"))?;
    let models = load_catalog(service).await?;
    let model = models
        .iter()
        .find(|m| model_ref(m).as_deref() == Some(reference))
        .ok_or_else(|| reject("model"))?;
    let caps = image_capabilities(model);
    let rule = &caps["edit"]["layer_decomposition"];
    let order = rule["order"]
        .as_str()
        .ok_or_else(|| reject("layer_decomposition"))?;
    let object = payload
        .as_object_mut()
        .ok_or_else(|| invalid("Invalid image payload"))?;
    object.remove("layer_count");
    let labels = object.remove("layer_names").unwrap_or(Value::Null);
    match rule["method"].as_str() {
        Some(key @ ("layers" | "num_layers")) => {
            object.insert(key.to_owned(), json!(n));
        }
        Some("prompt") => {}
        _ => return Err(reject("layer_decomposition")),
    }
    let prompt = layer_prompt(request, n, &labels);
    if prompt.chars().count() > super::super::MAX_PROMPT_CHARS {
        return Err(invalid("Layer prompt exceeds the prompt limit"));
    }
    object.insert("prompt".into(), Value::String(prompt));
    object.insert("output_format".into(), json!("png"));
    Ok(Some(order.to_owned()))
}

pub(super) fn layer_prompt(request: &ImageRequest, n: u64, labels: &Value) -> String {
    let prompt = request.prompt.as_deref().unwrap_or_default();
    let names = labels
        .as_array()
        .map(|_| format!(" Requested layer names from bottom to top: {labels}."))
        .unwrap_or_default();
    format!("{prompt}\nDecompose the source into {n} separate full-canvas registered PNG layers including a filled background and transparent RGBA foregrounds. Keep the original aspect ratio, pixel coordinates and scale. Do not crop, recenter, or make a contact sheet.{names}")
}
