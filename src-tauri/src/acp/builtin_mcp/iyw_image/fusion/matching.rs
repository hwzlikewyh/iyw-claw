use super::super::{inspection, request::FallbackRequest};
use serde_json::{json, Value};

use super::{
    capabilities, load_catalog, model_ref, supports_operation, ImageRequest, IywGatewayService,
    PreparedImage,
};
use crate::acp::builtin_mcp::iyw_image_models::image_capabilities;
use crate::acp::model_availability::{self, ModelAvailability, ModelKind};

pub(in crate::acp::builtin_mcp::iyw_image) async fn auto_model(
    service: &IywGatewayService,
    (request, kind): (&ImageRequest, &str),
    images: &[PreparedImage],
) -> Result<Option<Selection>, rmcp::ErrorData> {
    if !matches!(kind, "generate" | "edit") || request.parameters.contains_key("model") {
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
    let models = match load_catalog(service).await {
        Ok(models) => models,
        Err(error) => {
            // 只有「偏好」要满足时，目录读不到就照旧直接提交；一旦有停用或需要按约束匹配，
            // 读不到目录就无法保证不命中停用的模型，必须失败。
            if matching || enforce {
                return Err(error);
            }
            tracing::warn!(
                kind,
                "[iyw-image] model catalog unavailable; submitting without the configured default image model"
            );
            return Ok(None);
        }
    };
    // 设置页指定的默认生图模型优先于自动匹配。
    if let Some(preferred) = preferred.as_deref() {
        if let Some(selection) = preferred_model(&models, preferred, (request, kind), images) {
            return Ok(Some(selection));
        }
    }
    if !matching {
        if !enforce {
            return Ok(None);
        }
        // 停用集要执行：model 不能留给 Fusion 自己挑，否则可能命中被停用的模型。
        // 先走平台声明的自动优先级；没有带优先级的候选时按目录顺序取第一个未停用的模型。
        return choose(&models, &availability, (request, kind), images)
            .or_else(|| first_enabled(&models, &availability, (request, kind), images))
            .map(Some)
            .ok_or_else(unavailable);
    }
    let choice = choose(&models, &availability, (request, kind), images);
    let declared_priority = models
        .iter()
        .any(|model| image_capabilities(model)[kind]["auto_priority"].is_number());
    // 目录里没有任何模型声明自动优先级时 model 会交给 Fusion 自己挑，同样可能命中停用的模型。
    if choice.is_none() && enforce && !requires_native(request) && !declared_priority {
        return first_enabled(&models, &availability, (request, kind), images)
            .map(Some)
            .ok_or_else(unavailable);
    }
    if choice.is_none() && (requires_native(request) || declared_priority) {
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

// 设置页指定的默认生图模型。它只是偏好：只有当平台的匹配器也会把它当候选时
// （声明支持该操作、参数都在声明范围内）才采用，否则退回自动匹配并记日志。
// 这样配了默认不会让本来能出的图出不来，也不会绕过 image_auto_match_unavailable
// 把平台接不住的请求硬塞给默认模型。停用是硬约束：`effective_default` 已经把
// 被停用的默认值等同于「自动选择」。
fn preferred_model(
    models: &[Value],
    preferred: &str,
    (request, kind): (&ImageRequest, &str),
    images: &[PreparedImage],
) -> Option<Selection> {
    let model = models.iter().find(|model| {
        model
            .get("id")
            .and_then(Value::as_str)
            .is_some_and(|id| id.trim().eq_ignore_ascii_case(preferred.trim()))
    })?;
    if !supports_operation(model, kind == "edit") {
        tracing::warn!(
            kind,
            "[iyw-image] configured default image model does not support this operation; matching automatically"
        );
        return None;
    }
    let caps = image_capabilities(model);
    let op = &caps[kind];
    if !declared(op, request, images)
        || capabilities::validate_operation(op, request, images).is_err()
    {
        tracing::warn!(
            kind,
            "[iyw-image] configured default image model rejects this request; matching automatically"
        );
        return None;
    }
    Some(Selection {
        reference: model_ref(model)?,
        mapped: None,
    })
}

fn disabled_by_user(model: &Value, availability: &ModelAvailability) -> bool {
    model
        .get("id")
        .and_then(Value::as_str)
        .is_some_and(|id| availability.is_disabled(ModelKind::Image, id))
}

// 停用集生效、又没有任何带优先级的候选时的兜底：按 Fusion 已排序的目录顺序取第一个
// 未停用、支持该操作、且不会被本进程的能力校验拒掉的模型。校验与显式选择用的是同一套
// （`validate_operation`）：只有显式声明不支持、枚举不符或越界才会拒，声明缺失不算不支持，
// 所以普通请求不会被误伤；一个都过不了就报「没有可用模型」，而不是把请求交给 Fusion
// 赌它不挑到停用的模型。
fn first_enabled(
    models: &[Value],
    availability: &ModelAvailability,
    (request, kind): (&ImageRequest, &str),
    images: &[PreparedImage],
) -> Option<Selection> {
    for model in models
        .iter()
        .filter(|model| supports_operation(model, kind == "edit"))
        .filter(|model| !disabled_by_user(model, availability))
    {
        let caps = image_capabilities(model);
        if capabilities::validate_operation(&caps[kind], request, images).is_err() {
            continue;
        }
        if let Some(reference) = model_ref(model) {
            return Some(Selection {
                reference,
                mapped: None,
            });
        }
    }
    None
}

// 目录先按组织和操作过滤。相同优先级保留 Fusion 已排序的目录顺序。
fn choose(
    models: &[Value],
    availability: &ModelAvailability,
    (request, kind): (&ImageRequest, &str),
    images: &[PreparedImage],
) -> Option<Selection> {
    models
        .iter()
        .filter(|model| supports_operation(model, kind == "edit"))
        .filter(|model| !disabled_by_user(model, availability))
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
