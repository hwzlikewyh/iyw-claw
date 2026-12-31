use super::super::{inspection, request::FallbackRequest, ImageExecution};
use serde_json::{json, Value};
use std::sync::Arc;

use super::{
    capabilities, load_catalog, model_ref, refresh_catalog, supports_operation, ImageRequest,
    IywGatewayService, PreparedImage,
};
use crate::acp::builtin_mcp::iyw_image_models::image_capabilities;
use crate::acp::model_availability::{self, ModelAvailability, ModelKind};

pub(in crate::acp::builtin_mcp::iyw_image) async fn auto_model(
    service: &IywGatewayService,
    (request, kind): (&ImageRequest, &str),
    images: &[PreparedImage],
) -> Result<Option<Selection>, rmcp::ErrorData> {
    if !matches!(kind, "generate" | "edit")
        || super::requested_model(&request.parameters)?.is_some()
    {
        return Ok(None);
    }
    // 没配默认模型、没有停用、也不需要匹配时不能读目录：这条路径原本完全不依赖目录，
    // 目录取不到就会让本来能直接提交的请求失败。
    let availability = model_availability::current();
    let preferred = availability.effective_default(ModelKind::Image);
    let enforce = availability.has_disabled(ModelKind::Image);
    let matching = needs_match(request, images);
    if preferred.is_none() && !enforce && !matching {
        return Ok(None);
    }
    let models = match auto_catalog(service, preferred.as_deref()).await {
        Ok(models) => models,
        Err(error) if matching || enforce => return Err(error),
        Err(_) => {
            tracing::warn!(kind, "[iyw-image] default image model catalog unavailable");
            return Ok(None);
        }
    };
    let execution = ImageExecution {
        request,
        kind,
        images,
    };
    let strict = matching && (requires_native(request) || has_priority(&models, kind));
    if let Some(id) = preferred {
        let model = by_id(&models, &id);
        if let Some(selection) = model.and_then(|model| compatible(model, execution, strict)) {
            return Ok(Some(selection));
        }
        tracing::warn!(
            kind,
            in_catalog = model.is_some(),
            "[iyw-image] default unavailable for request; matching automatically"
        );
    }
    if !matching && !enforce {
        return Ok(None);
    }
    automatic_fallback(&models, (&availability, strict), execution)
}

fn by_id<'a>(models: &'a [Value], id: &str) -> Option<&'a Value> {
    models.iter().find(|model| {
        model["id"]
            .as_str()
            .is_some_and(|value| value.trim().eq_ignore_ascii_case(id))
    })
}

// 设置页可能刚刷新过目录。工具缓存找不到新选的模型时，复用手选流程的一次刷新。
async fn auto_catalog(
    service: &IywGatewayService,
    preferred: Option<&str>,
) -> Result<Arc<Vec<Value>>, rmcp::ErrorData> {
    let models = load_catalog(service).await?;
    if preferred.is_some_and(|id| by_id(&models, id).is_none()) {
        return refresh_catalog(service, &models).await;
    }
    Ok(models)
}

fn has_priority(models: &[Value], kind: &str) -> bool {
    models
        .iter()
        .any(|model| image_capabilities(model)[kind]["auto_priority"].is_number())
}

fn automatic_fallback(
    models: &[Value],
    (availability, strict): (&ModelAvailability, bool),
    execution: ImageExecution<'_>,
) -> Result<Option<Selection>, rmcp::ErrorData> {
    let kind = execution.kind;
    let choice = choose(models, availability, execution);
    if choice.is_none() && strict {
        tracing::warn!(
            kind,
            execution_status = "not_started",
            "[iyw-image] no compatible automatic model"
        );
        return Err(rmcp::ErrorData::invalid_params(
            "No enabled automatic image model matches all constraints. No generation started. Check Fusion image priorities and operation capabilities, and note that models disabled in Settings are excluded. Preserve the requested format and size.",
            Some(json!({"code":"image_auto_match_unavailable","retryable":false,"execution_status":"not_started"})),
        ));
    }
    // 有停用项时必须绑定具体模型，不能把选择留给不了解本机设置的端点。
    if choice.is_none() && availability.has_disabled(ModelKind::Image) {
        return models
            .iter()
            .filter(|model| !disabled_by_user(model, availability))
            .find_map(|model| compatible(model, execution, false))
            .map(Some)
            .ok_or_else(unavailable);
    }
    Ok(choice)
}

fn unavailable() -> rmcp::ErrorData {
    rmcp::ErrorData::invalid_params(
        "No enabled image model supports this operation. No generation started. Enable an image model in Settings or check the Fusion image catalog.",
        Some(json!({"code":"image_model_unavailable","retryable":false,"execution_status":"not_started"})),
    )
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

// 普通默认请求与手选共用能力校验，旧目录缺少可选字段时仍可用。
// 要求原生能力或已启用按约束匹配的请求，仍必须具备完整的匹配声明。
fn compatible(model: &Value, execution: ImageExecution<'_>, strict: bool) -> Option<Selection> {
    if !supports_operation(model, execution.kind == "edit") {
        return None;
    }
    let caps = image_capabilities(model);
    select_candidate((model, &caps[execution.kind]), execution, strict)
}

fn select_candidate(
    (model, op): (&Value, &Value),
    execution: ImageExecution<'_>,
    strict: bool,
) -> Option<Selection> {
    let mapped = mapped_tier(op, execution.request, execution.kind);
    let candidate = mapped.as_ref().unwrap_or(execution.request);
    if strict && !declared(op, candidate, execution.images) {
        return None;
    }
    capabilities::validate_operation(op, candidate, execution.images).ok()?;
    Some(Selection {
        reference: model_ref(model)?,
        mapped,
    })
}

fn disabled_by_user(model: &Value, availability: &ModelAvailability) -> bool {
    model["id"]
        .as_str()
        .is_some_and(|id| availability.is_disabled(ModelKind::Image, id))
}

// 目录先按组织和操作过滤。相同优先级保留 Fusion 已排序的目录顺序。
fn choose(
    models: &[Value],
    availability: &ModelAvailability,
    execution: ImageExecution<'_>,
) -> Option<Selection> {
    models
        .iter()
        .filter(|model| supports_operation(model, execution.kind == "edit"))
        .filter(|model| !disabled_by_user(model, availability))
        .filter_map(|model| {
            let caps = image_capabilities(model);
            let op = &caps[execution.kind];
            let priority = op["auto_priority"].as_u64()?;
            let selection = select_candidate((model, op), execution, true)?;
            Some((priority, selection))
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
