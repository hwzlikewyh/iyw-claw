use reqwest::Url;
use rmcp::{model::CallToolResult, ErrorData};
use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::authority::SessionContext;
use super::capability::ResolvedCapability;
use super::delivery::RelayDelivery;
use super::handler::BuiltinMcpHandler;
use super::interaction_tools::ASK_TOOL;
use super::invocation::{ensure_active, execute_invocation, InvocationContext};

const STANDARD_CHANNEL: u64 = 4;
const PREMIUM_CHANNEL: u64 = 3;
const INTERNAL_CHANNEL: u64 = 5;
const CONFIRM: &str = "确认本次生成";

pub(super) enum VideoEndpoint {
    Commerce,
    Fusion,
}

pub(super) fn video_endpoint(url: &Url) -> Option<VideoEndpoint> {
    let path = urlencoding::decode(url.path()).unwrap_or_else(|_| url.path().into());
    let path = path.trim_end_matches('/').to_ascii_lowercase();
    if path.ends_with("/commerce/videogenerator") {
        Some(VideoEndpoint::Commerce)
    } else if path.ends_with("/iyw-fusion-api/v1/videos") {
        Some(VideoEndpoint::Fusion)
    } else {
        None
    }
}

/// 与工作台一致，通道 3 的实际请求可以没有 videoModel。旧单图工具的 mode 只表示画质。
fn commerce_model(body: &Map<String, Value>) -> Result<(u64, &'static str), ErrorData> {
    let channel = match body.get("modelChannel") {
        None | Some(Value::Null) => None,
        Some(Value::String(value)) => Some(value.trim().parse().map_err(|_| invalid_model())?),
        Some(value) => Some(value.as_u64().ok_or_else(invalid_model)?),
    };
    let model = match body.get("videoModel") {
        None | Some(Value::Null) => "",
        Some(Value::String(value)) => value.trim(),
        _ => return Err(invalid_model()),
    };
    Ok(match (channel, model) {
        (None | Some(STANDARD_CHANNEL), "" | "low" | "fast") => (STANDARD_CHANNEL, "low"),
        (None | Some(STANDARD_CHANNEL), "wan") => (STANDARD_CHANNEL, "wan"),
        (None | Some(INTERNAL_CHANNEL), "agent") | (Some(INTERNAL_CHANNEL), "") => {
            (INTERNAL_CHANNEL, "agent")
        }
        (None | Some(PREMIUM_CHANNEL), "seedance") | (Some(PREMIUM_CHANNEL), "") => {
            (PREMIUM_CHANNEL, "seedance")
        }
        _ => return Err(invalid_model()),
    })
}

pub(super) fn premium_request(body: &Map<String, Value>) -> bool {
    matches!(commerce_model(body), Ok((PREMIUM_CHANNEL, _)))
}

pub(super) fn prepare_commerce(body: &mut Map<String, Value>) -> Result<Option<Charge>, ErrorData> {
    let (channel, model) = commerce_model(body)?;
    body.insert("modelChannel".into(), json!(channel));
    body.entry("channelName").or_insert(json!("视频生成"));
    body.entry("toolName").or_insert(json!("video"));
    if channel == PREMIUM_CHANNEL {
        body.remove("videoModel");
        body.entry("mode").or_insert(json!("normal"));
        return Ok(Some(Charge::Premium {
            seconds: body.get("duration").and_then(Value::as_f64),
            hd: body.get("mode").and_then(Value::as_str) == Some("hd"),
        }));
    }
    if channel == STANDARD_CHANNEL && body.get("mode").and_then(Value::as_str) == Some("hd") {
        return Err(ErrorData::invalid_params(
            "The selected video model does not support mode=hd. Keep the user's quality requirement. Explain the 720p limit and ask before changing the model or resolution. No task was submitted.",
            Some(json!({"code":"video_quality_conflict", "execution_status":"not_started", "retryable":false})),
        ));
    }
    body.insert("videoModel".into(), json!(model));
    body.remove("mode");
    if channel == STANDARD_CHANNEL {
        body.entry("scene").or_insert(json!("free"));
        body.entry("resolution").or_insert(json!("720p"));
    }
    Ok(None)
}

fn invalid_model() -> ErrorData {
    ErrorData::invalid_params(
        "Unknown or conflicting video model and channel. Use the documented videoGenerator route. No task was submitted.",
        Some(json!({"code":"video_invalid_model", "execution_status":"not_started"})),
    )
}

pub(super) enum Charge {
    Premium { seconds: Option<f64>, hd: bool },
    Higher(Option<f64>),
    Unverified(Option<f64>),
}

impl Charge {
    fn question(&self) -> String {
        let (reason, seconds) = match self {
            Self::Premium { seconds, hd: true } => {
                ("本次将使用高价模型的高清模式，消耗的点数较多。", seconds)
            }
            Self::Premium { seconds, hd: false } => {
                ("本次将使用高价模型，消耗的点数较多。", seconds)
            }
            Self::Higher(seconds) => ("当前模型的每秒费用高于低价模型。", seconds),
            Self::Unverified(seconds) => (
                "暂时无法确认当前模型是否为低价模型，可能消耗较多点数。",
                seconds,
            ),
        };
        let duration = seconds.map(|s| format!(" {s} 秒的")).unwrap_or_default();
        format!("{reason}确认继续生成{duration}视频吗？")
    }
}

/// 每次高价提交独立提问，不缓存用户答案。
pub(super) struct VideoApproval {
    pub handler: BuiltinMcpHandler,
    pub authority: SessionContext,
    pub delivery: Option<RelayDelivery>,
    pub request_id: Value,
    pub cancel: CancellationToken,
}

impl VideoApproval {
    pub async fn confirm(&self, charge: Charge) -> Result<(), ErrorData> {
        ensure_active(&self.authority, &self.cancel)?;
        if !self.authority.features().should_list(ASK_TOOL) {
            tracing::warn!(target: "builtin_mcp", execution_status = "not_started",
                "[iyw-video] session cannot request cost approval");
            return Err(not_approved());
        }
        let invocation = ResolvedCapability {
            tool_name: ASK_TOOL.into(),
            arguments: json!({"questions": [{
                "id": "video-cost-approval",
                "header": "视频生成费用",
                "question": charge.question(),
                "options": [
                    {"label": "取消", "description": "不提交本次视频任务，不消耗点数。"},
                    {"label": CONFIRM, "description": "仅同意本次生成，后续任务仍默认使用低价模型。"}
                ]
            }]}),
            delivery_ack: None,
        };
        let context = InvocationContext {
            authority: self.authority.clone(),
            delivery: self.delivery.clone(),
            invocation,
            request_id: self.request_id.clone(),
            request_cancel: self.cancel.clone(),
        };
        tracing::info!(target: "builtin_mcp", "[iyw-video] requesting cost approval");
        let result = execute_invocation(self.handler.invocation_dependencies(), context)
            .await
            .map_err(|error| {
                tracing::warn!(target: "builtin_mcp", code = error.code.0,
                    execution_status = "not_started", "[iyw-video] cost approval request failed");
                not_approved()
            })?;
        ensure_active(&self.authority, &self.cancel)?;
        if !approved(&result) {
            tracing::info!(target: "builtin_mcp", interaction_failed = result.is_error == Some(true),
                execution_status = "not_started", "[iyw-video] no cost approval");
            return Err(not_approved());
        }
        tracing::info!(target: "builtin_mcp", "[iyw-video] approved one video submission");
        Ok(())
    }
}

fn approved(result: &CallToolResult) -> bool {
    let Some(reply) = &result.structured_content else {
        return false;
    };
    result.is_error != Some(true)
        && reply["status"] == "answered"
        && reply["declined"] == false
        && reply["answers"]
            .as_array()
            .is_some_and(|answers| answers.len() == 1)
        && reply["answers"][0]["selected"] == json!([CONFIRM])
}

pub(super) fn not_approved() -> ErrorData {
    ErrorData::invalid_request(
        "Video cost was not approved. No video task was submitted. Stop without retrying or switching routes.",
        Some(json!({"code":"video_not_approved", "execution_status":"not_started", "retryable":false})),
    )
}
