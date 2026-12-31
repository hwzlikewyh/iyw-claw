use rmcp::ErrorData;
use serde_json::{json, Value};

use super::super::iyw_video_models::{
    display_name, is_model_ref, load_catalog, model_ref, supports_video,
};
use super::super::iyw_video_policy::{Charge, VideoApproval};
use super::{invalid, IywGatewayService, VideoRequest};
use crate::acp::model_availability::{self, ModelKind};

struct Candidate<'a> {
    model: &'a Value,
    rate: Option<Rate<'a>>,
    enabled: bool,
    preferred: bool,
}

#[derive(Clone, Copy)]
struct Rate<'a> {
    currency: &'a str,
    unit: f64,
}

pub(super) async fn resolve(
    service: &IywGatewayService,
    request: &VideoRequest,
    approval: &VideoApproval,
) -> Result<(String, String), ErrorData> {
    let catalog = load_catalog(service).await?;
    let models = candidates(&catalog, request);
    let selected = choose(&models, request.model_ref.as_deref())?;
    let charge = confirmation(selected, &models, request.seconds);
    tracing::info!(target: "builtin_mcp", explicit = request.model_ref.is_some(),
        approval_required = charge.is_some(), "[iyw-video] video model selected");
    if let Some(charge) = charge {
        Box::pin(approval.confirm(charge)).await?;
        if model_availability::entry_disabled(ModelKind::Video, selected.model) {
            return Err(disabled());
        }
    }
    let id = selected.model["id"]
        .as_str()
        .expect("supports_video validated id");
    Ok((
        id.to_owned(),
        display_name(selected.model, &catalog).to_owned(),
    ))
}

fn candidates<'a>(catalog: &'a [Value], request: &VideoRequest) -> Vec<Candidate<'a>> {
    let settings = model_availability::current();
    let preferred = settings.effective_default(ModelKind::Video);
    catalog
        .iter()
        .filter(|model| supports_video(model))
        .map(|model| {
            let id = model["id"].as_str().unwrap_or_default();
            Candidate {
                model,
                rate: rate(model, request),
                enabled: !settings.is_disabled(ModelKind::Video, id),
                preferred: preferred
                    .as_ref()
                    .is_some_and(|name| id.eq_ignore_ascii_case(name.trim())),
            }
        })
        .collect()
}

fn choose<'a>(
    models: &'a [Candidate<'a>],
    requested: Option<&str>,
) -> Result<&'a Candidate<'a>, ErrorData> {
    if !models.iter().any(|model| model.enabled) {
        let message = if models.is_empty() {
            "No video model is available for this account. Do not retry with the same request."
        } else {
            "Every video model is disabled in Settings. No task was submitted. Report this to the user instead of retrying."
        };
        return Err(ErrorData::invalid_request(
            message,
            Some(json!({"code": "video_model_unavailable", "execution_status": "not_started"})),
        ));
    }
    if let Some(reference) = requested {
        if !is_model_ref(reference) {
            return Err(invalid("parameters.model must be an opaque model_ref from list_iyw_video_models. Raw model IDs and display names are rejected"));
        }
        let selected = models
            .iter()
            .find(|item| model_ref(item.model).as_deref() == Some(reference))
            .ok_or_else(|| invalid("parameters.model is unavailable. Refresh list_iyw_video_models once and select its current model_ref; never use a raw model ID or display name"))?;
        return selected.enabled.then_some(selected).ok_or_else(disabled);
    }

    lowest_rate(models).ok_or_else(disabled)
}

// 同币种才比较单价。默认设置仅在同价或无法比较时决定优先顺序。
fn lowest_rate<'a>(models: &'a [Candidate<'a>]) -> Option<&'a Candidate<'a>> {
    let enabled = models.iter().filter(|model| model.enabled);
    let currency = enabled
        .clone()
        .find_map(|item| item.rate.map(|rate| rate.currency));
    let comparable = enabled
        .clone()
        .filter_map(|item| item.rate)
        .all(|rate| Some(rate.currency) == currency);
    let rank = |item: &Candidate<'_>| {
        if comparable {
            item.rate.map_or(f64::INFINITY, |rate| rate.unit)
        } else {
            f64::INFINITY
        }
    };
    enabled.min_by(|a, b| {
        rank(a)
            .total_cmp(&rank(b))
            .then_with(|| b.preferred.cmp(&a.preferred))
    })
}

fn disabled() -> ErrorData {
    invalid("The video model was disabled in Settings. No task was submitted. Select an enabled model_ref or omit parameters.model for low-cost selection")
}

fn confirmation(
    selected: &Candidate<'_>,
    models: &[Candidate<'_>],
    seconds: Option<f64>,
) -> Option<Charge> {
    let Some(rate) = selected.rate else {
        return Some(Charge::Unverified(seconds));
    };
    // 停用低价模型不会把更贵的模型变成低价模型。
    let mut comparable = models.len() > 1;
    for other in models
        .iter()
        .filter(|other| other.model["id"] != selected.model["id"])
    {
        let Some(price) = other.rate.filter(|price| price.currency == rate.currency) else {
            comparable = false;
            continue;
        };
        if price.unit < rate.unit {
            return Some(Charge::Higher(seconds));
        }
    }
    (!comparable).then_some(Charge::Unverified(seconds))
}

// 按 Fusion 的 VideoTierUnitPrice 顺序匹配。当前工具只支持参考图片，size 原样参与匹配。
fn rate<'a>(model: &'a Value, request: &VideoRequest) -> Option<Rate<'a>> {
    let [price] = model["prices"].as_array()?.as_slice() else {
        return None;
    };
    if price["video_billing_mode"] != "per_second" {
        return None;
    }
    let currency = price["currency"].as_str()?.trim();
    let tiers = &price["video_price_tiers"];
    let size = request.size.as_deref().map(str::to_ascii_lowercase);
    let positive = |v: &Value| v.as_f64().filter(|value| value.is_finite() && *value > 0.0);
    let unit = size
        .as_deref()
        .filter(|_| request.input_reference.is_some())
        .and_then(|key| positive(&tiers[format!("{key}_media")]))
        .or_else(|| size.as_deref().and_then(|key| positive(&tiers[key])))
        .or_else(|| positive(&tiers["default"]))
        .or_else(|| positive(&price["video_unit_price"]))?;
    (!currency.is_empty()).then_some(Rate { currency, unit })
}
