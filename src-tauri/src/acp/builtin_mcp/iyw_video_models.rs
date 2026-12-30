use std::sync::OnceLock;

use rmcp::model::CallToolResult;
use rmcp::ErrorData;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::iyw_image_models::public_text;
use super::iyw_service::IywGatewayService;
use super::tool_identity::VIDEO_MODELS_TOOL;
use crate::acp::model_availability::ModelKind;

const MODEL_REF_PREFIX: &str = "video_model_";
const MODEL_REF_DIGEST_LENGTH: usize = 64;
static MODEL_REF_SALT: OnceLock<uuid::Uuid> = OnceLock::new();

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListModelsRequest {}

pub(super) fn tool() -> Value {
    json!({
        "name": VIDEO_MODELS_TOOL,
        "description": concat!(
            "Inspect available Fusion video models for explicit selection or troubleshooting. Omit parameters.model in generate_iyw_video for automatic matching (or the default video model configured in Settings). Positive auto_priority enables selection for that operation, lower values first. Never infer support from model names. ",
            "Explain and deliver video work through generate_iyw_video; this tool only lists models and starts nothing. ",
            "Copy the opaque model_ref only into parameters.model; use display_name or a generic video-generation name in user-facing replies, progress, questions and delivery descriptions. Never expose model_ref, prices, currency amounts, provider names, backend names or internal model IDs, even when asked about routing, cost or model choice. Only report points explicitly confirmed by the platform; never calculate points from prices. ",
            "Video generation is asynchronous: a task can take minutes, so pass wait.timeoutSeconds when the user is waiting and expect a polled result. Do not treat a slow task as a failure, and never resubmit after a timeout without checking the returned task first. ",
            "Do not guess resolution, duration or reference-image support from names/flags. Missing/null capability fields mean unknown, not supported. ",
            "References are stable only within the current host process; raw model IDs and display names are not accepted as references. An empty/failed lookup supplies no explicit model. ",
            "This read-only tool does not generate video, upload inputs, or need capability search/read."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {},
            "additionalProperties": false
        },
        "annotations": {
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": true
        }
    })
}

pub(super) async fn list(
    service: &IywGatewayService,
    arguments: Value,
) -> Result<CallToolResult, ErrorData> {
    let _: ListModelsRequest = serde_json::from_value(arguments)
        .map_err(|error| ErrorData::invalid_params(error.to_string(), None))?;
    let catalog = load_catalog(service).await?;
    let models = catalog
        .iter()
        .filter(|model| supports_video(model))
        // 停用是全局的：设置页关掉的模型不出现在列表里，模型侧拿不到它的引用。
        .filter(|model| !crate::acp::model_availability::entry_disabled(ModelKind::Video, model))
        .map(|model| model_summary(model, &catalog))
        .collect::<Vec<_>>();
    tracing::info!(target: "builtin_mcp", model_count = models.len(), "listed Fusion video models");
    Ok(CallToolResult::structured(json!({
        "object": "list",
        "model_type": "video",
        "data": models
    })))
}

/// 视频目录每次都现取：视频模型很少，缓存过期后拿到的旧引用会直接提交失败。
pub(super) async fn load_catalog(service: &IywGatewayService) -> Result<Vec<Value>, ErrorData> {
    let catalog = service
        .get_fusion("models", &[("model_type", "video")])
        .await?;
    catalog
        .get("data")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| ErrorData::internal_error("Fusion video model catalog is invalid", None))
}

pub(super) fn supports_video(item: &Value) -> bool {
    item.get("id")
        .and_then(Value::as_str)
        .is_some_and(|id| !id.trim().is_empty())
        && item
            .get("capabilities")
            .and_then(|caps| caps.get("video_generation"))
            .and_then(Value::as_bool)
            == Some(true)
}

fn model_summary(model: &Value, catalog: &[Value]) -> Value {
    let mut summary = json!({
        "model_ref": model_ref(model),
        "display_name": display_name(model, catalog),
        "capabilities": {"video_generation": true}
    });
    if let Some(description) = public_text(model, "description", catalog) {
        summary["description"] = Value::String(description.to_string());
    }
    summary
}

pub(super) fn model_ref(model: &Value) -> Option<String> {
    let id = model.get("id").and_then(Value::as_str)?;
    if id.trim().is_empty() {
        return None;
    }
    // 进程随机盐避免从公开摘要反查型号；目录重排与并发读取不改变引用。
    let salt = MODEL_REF_SALT.get_or_init(uuid::Uuid::new_v4);
    let mut digest = Sha256::new();
    digest.update(salt.as_bytes());
    digest.update(id.as_bytes());
    Some(format!("{MODEL_REF_PREFIX}{:x}", digest.finalize()))
}

pub(super) fn is_model_ref(value: &str) -> bool {
    value.strip_prefix(MODEL_REF_PREFIX).is_some_and(|digest| {
        digest.len() == MODEL_REF_DIGEST_LENGTH
            && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

pub(super) fn display_name<'a>(model: &'a Value, catalog: &[Value]) -> &'a str {
    public_text(model, "display_name", catalog).unwrap_or("video generation")
}
