use serde_json::Value;

use super::super::{
    fusion, invalid, preflight_kind, result::is_layer_operation, validate_request, ImageRequest,
    IywGatewayService, PreparedImage,
};
use crate::acp::builtin_mcp::iyw_tool_policy::ensure_image_enabled;

use super::super::limits::MAX_FALLBACKS;
const SOURCE_FIELDS: [&str; 9] = [
    "images",
    "image",
    "imageUrls",
    "imageUrl",
    "reference",
    "productImg",
    "styleImg",
    "reference_image",
    "mask",
];

pub(in crate::acp::builtin_mcp::iyw_image) fn prepare_candidates(
    request: &ImageRequest,
    kind: &str,
    images: &[PreparedImage],
) -> Result<Vec<ImageRequest>, rmcp::ErrorData> {
    if request.fallbacks.len() > MAX_FALLBACKS {
        return Err(invalid("fallbacks accepts at most 3 candidates"));
    }
    let fallbacks = super::platform::candidates(request, kind);
    if fallbacks.is_empty() {
        return Ok(Vec::new());
    }
    validate_counts(request)?;
    let mut candidates: Vec<ImageRequest> = Vec::new();
    for fallback in &fallbacks {
        if fallback.kind.trim().is_empty() || fallback.kind == "auto" {
            return Err(invalid("each fallback requires an explicit type"));
        }
        ensure_image_enabled(Some(&fallback.kind))?;
        let candidate = request.candidate(fallback, kind);
        validate_request(&candidate)?;
        if !request.fallbacks.is_empty() {
            validate_counts(&candidate)?;
        }
        validate_preserved_inputs(request, &candidate, kind)?;
        preflight_kind(&candidate, &fallback.kind, images)?;
        if same_route(request, kind, &candidate)
            || candidates.iter().any(|previous| {
                same_route(
                    previous,
                    previous.kind.as_deref().unwrap_or_default(),
                    &candidate,
                )
            })
        {
            return Err(invalid(
                "fallback candidates must not repeat the same type and parameters",
            ));
        }
        candidates.push(candidate);
    }
    Ok(candidates)
}

fn validate_preserved_inputs(
    request: &ImageRequest,
    candidate: &ImageRequest,
    kind: &str,
) -> Result<(), rmcp::ErrorData> {
    let next = candidate.kind.as_deref().unwrap_or_default();
    if is_layer_operation(kind) && !is_layer_operation(next) {
        return Err(invalid(
            "Layer separation requires a split-layers or separate-layers fallback",
        ));
    }
    if matches!(kind, "generate" | "edit") {
        validate_resolution(request, candidate, next)?;
        preserve_artwork(request, candidate, next)?;
    }
    if request.parameters.get("background").and_then(Value::as_str) == Some("transparent")
        && (!matches!(candidate.kind.as_deref(), Some("generate" | "edit"))
            || candidate
                .parameters
                .get("background")
                .and_then(Value::as_str)
                != Some("transparent"))
    {
        return Err(invalid("fallbacks must preserve required background=transparent and use a compatible generate/edit model"));
    }
    if candidate.parameters.contains_key("prompt")
        || SOURCE_FIELDS
            .iter()
            .any(|key| candidate.parameters.contains_key(*key))
    {
        return Err(invalid("fallbacks inherit the original prompt, images and mask; do not replace them in parameters"));
    }
    Ok(())
}

fn preserve_artwork(
    request: &ImageRequest,
    candidate: &ImageRequest,
    next: &str,
) -> Result<(), rmcp::ErrorData> {
    let params = &request.parameters;
    let native = matches!(
        params.get("output_format").and_then(Value::as_str),
        Some("gif" | "svg")
    );
    if !native && !params.contains_key("layer_count") {
        return Ok(());
    }
    if !matches!(next, "generate" | "edit") {
        return Err(invalid(
            "Fallback must preserve the requested artwork format",
        ));
    }
    for key in [
        "output_format",
        "frame_count",
        "frame_duration_ms",
        "layer_count",
        "layer_names",
    ] {
        if params.get(key) != candidate.parameters.get(key) {
            return Err(invalid(format!("Fallback must preserve parameters.{key}")));
        }
    }
    Ok(())
}

fn validate_resolution(
    request: &ImageRequest,
    candidate: &ImageRequest,
    next: &str,
) -> Result<(), rmcp::ErrorData> {
    for key in ["resolution", "size"] {
        let Some(value) = request.parameters.get(key).and_then(Value::as_str) else {
            continue;
        };
        if value == "auto" {
            continue;
        }
        if !matches!(next, "generate" | "edit")
            || candidate.parameters.get(key).and_then(Value::as_str) != Some(value)
        {
            return Err(invalid(format!(
                "fallbacks must preserve the requested parameters.{key}"
            )));
        }
    }
    Ok(())
}

fn validate_counts(request: &ImageRequest) -> Result<(), rmcp::ErrorData> {
    if request.parameters.contains_key("n") || request.parameters.contains_key("batchSize") {
        return Err(invalid("requests with fallbacks must use count instead of parameters.n or parameters.batchSize"));
    }
    Ok(())
}

fn same_route(initial: &ImageRequest, kind: &str, candidate: &ImageRequest) -> bool {
    let mut parameters = initial.parameters.clone();
    parameters.remove("prompt");
    candidate.kind.as_deref() == Some(kind) && parameters == candidate.parameters
}

pub(in crate::acp::builtin_mcp::iyw_image) async fn validate_models(
    service: &IywGatewayService,
    initial: (&ImageRequest, &str),
    (candidates, images): (&[ImageRequest], &[PreparedImage]),
) -> Result<(), rmcp::ErrorData> {
    let requests = std::iter::once(initial)
        .chain(candidates.iter().map(|request| {
            (
                request,
                request.kind.as_deref().expect("candidate type validated"),
            )
        }))
        .filter(|(_, kind)| matches!(*kind, "generate" | "edit"))
        .collect::<Vec<_>>();
    if requests.is_empty() {
        return Ok(());
    }
    for (request, kind) in requests {
        if request.parameters.get("model").is_none_or(Value::is_null) {
            fusion::auto_model(service, (request, kind), images).await?;
            continue;
        }
        fusion::select_model(service, &request.parameters, kind == "edit").await?;
        let models = crate::acp::builtin_mcp::iyw_image_models::load_catalog(service).await?;
        fusion::validate_capabilities(&models, request, (kind, images))?;
    }
    Ok(())
}
