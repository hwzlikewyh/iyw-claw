use super::super::{inspection, request::FallbackRequest};
use serde_json::{json, Value};

use super::{
    capabilities, load_catalog, model_ref, supports_operation, ImageRequest, IywGatewayService,
    PreparedImage,
};
use crate::acp::builtin_mcp::iyw_image_models::image_capabilities;

pub(in crate::acp::builtin_mcp::iyw_image) async fn auto_model(
    service: &IywGatewayService,
    (request, kind): (&ImageRequest, &str),
    images: &[PreparedImage],
) -> Result<Option<Selection>, rmcp::ErrorData> {
    if !matches!(kind, "generate" | "edit")
        || request.parameters.contains_key("model")
        || !needs_match(request, images)
    {
        return Ok(None);
    }
    let models = load_catalog(service).await?;
    let choice = choose(&models, (request, kind), images);
    if choice.is_none()
        && (requires_native(request)
            || models
                .iter()
                .any(|m| image_capabilities(m)[kind]["auto_priority"].is_number()))
    {
        tracing::warn!(
            kind,
            execution_status = "not_started",
            "[iyw-image] no compatible automatic model"
        );
        return Err(rmcp::ErrorData::invalid_params(
            "No enabled automatic image model matches all constraints. No generation started. Check Fusion image priorities and operation capabilities. Preserve the requested format and size.",
            Some(json!({"code":"image_auto_match_unavailable","retryable":false,"execution_status":"not_started"})),
        ));
    }
    Ok(choice)
}

fn requires_native(request: &ImageRequest) -> bool {
    let p = &request.parameters;
    inspection::eight_k_tier(p)
        || inspection::requested_pixels(p).is_some_and(inspection::meets_uhd_floor)
        || p.contains_key("layer_count")
        || matches!(
            p.get("output_format").and_then(Value::as_str),
            Some("gif" | "svg")
        )
}

fn needs_match(request: &ImageRequest, images: &[PreparedImage]) -> bool {
    let p = &request.parameters;
    requires_native(request)
        || p.contains_key("resolution")
        || p.get("size").is_some_and(|v| v != "auto")
        || p.get("background").is_some_and(|v| v == "transparent")
        || p.contains_key("mask")
        || images.iter().any(|v| v.role == "mask")
        || images.len() > 1
        || p.get("quality").is_some_and(|v| v == "xhigh" || v == "max")
        || p.contains_key("complexity")
}

// 目录先按组织和操作过滤。相同优先级保留 Fusion 已排序的目录顺序。
fn choose(
    models: &[Value],
    (request, kind): (&ImageRequest, &str),
    images: &[PreparedImage],
) -> Option<Selection> {
    models
        .iter()
        .filter(|model| supports_operation(model, kind == "edit"))
        .filter_map(|model| {
            let caps = image_capabilities(model);
            let op = &caps[kind];
            let priority = op["auto_priority"].as_u64()?;
            let mapped = mapped_tier(op, request, kind);
            let candidate = mapped.as_ref().unwrap_or(request);
            if !declared(op, candidate, images) {
                return None;
            }
            capabilities::validate_operation(op, candidate, images).ok()?;
            Some((
                priority,
                Selection {
                    reference: model_ref(model)?,
                    mapped,
                },
            ))
        })
        .min_by_key(|(priority, _)| *priority)
        .map(|(_, reference)| reference)
}

fn declared(op: &Value, request: &ImageRequest, images: &[PreparedImage]) -> bool {
    let p = &request.parameters;
    let rules = &op["parameters"];
    let masked = p.contains_key("mask") || images.iter().any(|v| v.role == "mask");
    if masked && rules["mask"]["supported"] != true {
        return false;
    }
    if images.iter().filter(|v| v.role != "mask").count() > 1
        && !op["limits"]["max_images"].is_number()
    {
        return false;
    }
    if p.contains_key("layer_count") && !op["layer_decomposition"].is_object() {
        return false;
    }
    p.iter()
        .all(|(key, value)| declared_field(&rules[key], key, value))
}

fn declared_field(rule: &Value, key: &str, value: &Value) -> bool {
    match key {
        "layer_names" | "layer_count" | "mask" | "user" | "stream" | "partial_images" => true,
        "size" if value == "auto" => true,
        "size" => {
            rule["sizes"]
                .as_array()
                .is_some_and(|values| values.contains(value))
                || (value
                    .as_str()
                    .and_then(crate::acp::builtin_mcp::iyw_image_models::image_dimensions)
                    .is_some()
                    && rule["custom"]["max_edge"].is_number()
                    && rule["custom"]["max_pixels"].is_number())
        }
        "quality" | "resolution" | "background" | "complexity" | "output_format" | "style"
        | "moderation" | "input_fidelity" | "response_format" => {
            value == "auto"
                || rule["values"]
                    .as_array()
                    .is_some_and(|values| values.contains(value))
        }
        "n" if value.as_u64() == Some(1) => true,
        _ => {
            rule.is_object()
                && (rule["supported"] == true || rule["min"].is_number() || rule["max"].is_number())
        }
    }
}

pub(in crate::acp::builtin_mcp::iyw_image) struct Selection {
    reference: String,
    mapped: Option<ImageRequest>,
}

impl Selection {
    pub(in crate::acp::builtin_mcp::iyw_image) fn apply(self, request: &mut ImageRequest) {
        if let Some(mapped) = self.mapped {
            request.parameters = mapped.parameters;
        }
        request
            .parameters
            .insert("model".into(), Value::String(self.reference));
    }
}

// 只有单独的 8K 档位可换字段。绝不改写精确像素、画幅或同时指定的两个约束。
fn mapped_tier(op: &Value, request: &ImageRequest, kind: &str) -> Option<ImageRequest> {
    let p = &request.parameters;
    if !inspection::eight_k_tier(p) {
        return None;
    }
    let (from, to) = match (p.contains_key("resolution"), p.contains_key("size")) {
        (true, false) => ("resolution", "size"),
        (false, true) => ("size", "resolution"),
        _ => return None,
    };
    let tier = json!("8K");
    let rules = &op["parameters"];
    let key = if declared_field(&rules[from], from, &tier) {
        from
    } else {
        to
    };
    if key == from && p.get(from) == Some(&tier) {
        return None;
    }
    let mut parameters = p.clone();
    parameters.remove(from);
    parameters.insert(key.into(), tier);
    Some(request.candidate(
        &FallbackRequest {
            kind: kind.into(),
            parameters,
            wait: None,
        },
        kind,
    ))
}
