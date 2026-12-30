use std::time::{Duration, Instant};

use rmcp::model::CallToolResult;
use rmcp::ErrorData;
use serde_json::{json, Map, Value};

use super::authority::SessionContext;
use super::iyw_service::IywGatewayService;
use super::tool_identity::VIDEO_TOOL;
use crate::acp::model_availability::{self, ModelKind};

const DEFAULT_WAIT_SECONDS: u64 = 600;
/// 轮询窗口上限。必须比 `deadline::VIDEO_TIMEOUT`（三十分钟）小一个下载余量：
/// 窗口开满时工具还要能把「还没做完」的结构化结果回给调用方，并留出下载成片的时间，
/// 否则等满窗口就只剩 MCP 超时，调用方拿不到 task_id，也无法判断该不该重提。
/// `deadline` 直接引用这个常量，两边不会各改各的。
pub(super) const MAX_WAIT_SECONDS: u64 = 20 * 60;
const DEFAULT_POLL_SECONDS: f64 = 5.0;
const MAX_POLL_SECONDS: f64 = 30.0;
const MAX_PROMPT_CHARS: usize = 12_000;
const MAX_SECONDS: f64 = 3600.0;
const MAX_TASK_ID_LENGTH: usize = 128;
/// 连续多少次轮询失败后放弃。放弃不等于任务失败：结果里照样带 task_id。
const MAX_POLL_FAILURES: u32 = 5;
const GENERIC_MODEL_NAME: &str = "video generation";

pub(super) fn tool() -> Value {
    json!({
        "name": VIDEO_TOOL,
        "description": concat!(
            "Generate a video through Fusion. Video is asynchronous: this tool submits a task, polls it and returns the downloaded file as a conversation artifact. ",
            "Put the user's video description in prompt directly. parameters.model is optional and must be an opaque model_ref from list_iyw_video_models; omit it to use the default video model configured in Settings, and omit it as well when the user has no preference. Never invent a reference. ",
            "Use parameters.seconds for duration and parameters.size for the aspect/frame size only when the user asked for them; unsupported values are rejected by the platform, so do not guess. parameters.input_reference accepts an HTTPS URL for a first-frame or reference image. ",
            "wait.timeoutSeconds bounds the polling window. A slow task is not a failure: report progress honestly and do not resubmit. ",
            "Every result carries task_id, including timeouts, poll failures and download failures. The task may still be running and billable. To continue an existing task call this tool again with parameters.task_id set to that id and nothing else in parameters: that only polls and downloads, it never submits. Never resubmit a new task to 'retry' an existing one, because a second task is billed separately. ",
            "Use display_name or a generic video-generation name in user-facing replies, progress, questions and delivery descriptions. Never expose model_ref, prices, currency amounts, provider names, backend names or internal model IDs, even when asked about routing, cost or model choice. Only report points explicitly confirmed by the platform; never calculate points from prices."
        ),
        "inputSchema": {
            "type": "object",
            "properties": {
                "prompt": {
                    "type": "string",
                    "minLength": 1,
                    "maxLength": MAX_PROMPT_CHARS,
                    "description": "The video description. Required for a new task; omit it when parameters.task_id resumes an existing task."
                },
                "parameters": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "model": {
                            "type": "string",
                            "maxLength": 128,
                            "description": "Optional opaque model_ref copied from list_iyw_video_models. Omit to use the configured default video model."
                        },
                        "seconds": {
                            "type": "number",
                            "minimum": 1,
                            "maximum": MAX_SECONDS,
                            "description": "Requested duration in seconds. Omit to let the model use its own default."
                        },
                        "size": {
                            "type": "string",
                            "maxLength": 64,
                            "description": "Requested frame size or aspect label accepted by the model, for example 1280x720. Omit when the user has no preference."
                        },
                        "input_reference": {
                            "type": "string",
                            "maxLength": 2048,
                            "description": "Optional HTTPS URL of a first-frame or reference image."
                        },
                        "task_id": {
                            "type": "string",
                            "maxLength": MAX_TASK_ID_LENGTH,
                            "description": "Resume an existing task by the task_id returned earlier. Only polls and downloads; never submits. Cannot be combined with prompt, model, seconds, size or input_reference."
                        }
                    }
                },
                "wait": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "timeoutSeconds": {"type": "integer", "minimum": 30, "maximum": MAX_WAIT_SECONDS},
                        "pollIntervalSeconds": {"type": "number", "minimum": 1, "maximum": MAX_POLL_SECONDS}
                    }
                }
            },
            "additionalProperties": false
        }
    })
}

struct VideoRequest {
    prompt: Option<String>,
    model_ref: Option<String>,
    task_id: Option<String>,
    seconds: Option<f64>,
    size: Option<String>,
    input_reference: Option<String>,
    wait_seconds: u64,
    poll_seconds: f64,
}

fn parse(arguments: Value) -> Result<VideoRequest, ErrorData> {
    let root = arguments
        .as_object()
        .ok_or_else(|| invalid("arguments must be a JSON object"))?;
    let parameters = root.get("parameters").and_then(Value::as_object);
    let task_id = parameters
        .and_then(|value| value.get("task_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let prompt = root
        .get("prompt")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if let Some(task_id) = task_id.as_deref() {
        if !is_task_id(task_id) {
            return Err(invalid(
                "parameters.task_id must be a task id returned by this tool",
            ));
        }
        // 续跑只轮询和下载：带上任何提交参数都会被当成「再提交一次」。
        let extra = parameters.is_some_and(|value| value.keys().any(|key| key != "task_id"));
        if prompt.is_some() || extra {
            return Err(invalid(
                "parameters.task_id resumes an existing task and cannot be combined with prompt or other parameters",
            ));
        }
    } else {
        let Some(prompt) = prompt.as_deref() else {
            return Err(invalid(
                "prompt is required; put the user's video description in prompt directly",
            ));
        };
        if prompt.chars().count() > MAX_PROMPT_CHARS {
            return Err(invalid("prompt exceeds 12000 characters"));
        }
    }
    let model_ref = parameters
        .and_then(|value| value.get("model"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let seconds = parameters
        .and_then(|value| value.get("seconds"))
        .and_then(Value::as_f64);
    if seconds.is_some_and(|value| !(1.0..=MAX_SECONDS).contains(&value)) {
        return Err(invalid("seconds must be between 1 and 3600"));
    }
    let size = parameters
        .and_then(|value| value.get("size"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if size
        .as_ref()
        .is_some_and(|value| value.chars().count() > 64)
    {
        return Err(invalid("size is too long"));
    }
    let input_reference = parameters
        .and_then(|value| value.get("input_reference"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if let Some(reference) = input_reference.as_deref() {
        if !is_https_url(reference) {
            return Err(invalid("input_reference must be an absolute HTTPS URL"));
        }
    }
    let wait = root.get("wait").and_then(Value::as_object);
    let wait_seconds = wait
        .and_then(|value| value.get("timeoutSeconds"))
        .and_then(Value::as_u64)
        .filter(|value| (30..=MAX_WAIT_SECONDS).contains(value))
        .unwrap_or(DEFAULT_WAIT_SECONDS);
    let poll_seconds = wait
        .and_then(|value| value.get("pollIntervalSeconds"))
        .and_then(Value::as_f64)
        .filter(|value| (1.0..=MAX_POLL_SECONDS).contains(value))
        .unwrap_or(DEFAULT_POLL_SECONDS);
    Ok(VideoRequest {
        prompt,
        model_ref,
        task_id,
        seconds,
        size,
        input_reference,
        wait_seconds,
        poll_seconds,
    })
}

fn is_https_url(value: &str) -> bool {
    value
        .strip_prefix("https://")
        .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
}

/// 任务号只允许出现在 Fusion 返回里的那类字符（Fusion 给的是雪花 ID 的十进制串）：
/// 它会被拼进 `videos/{id}` 路径，放行 `/` 或 `.` 就等于让调用方指到别的端点上。
fn is_task_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_TASK_ID_LENGTH
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

pub(super) async fn generate(
    service: &IywGatewayService,
    authority: &SessionContext,
    arguments: Value,
) -> Result<CallToolResult, ErrorData> {
    let request = parse(arguments)?;
    let (video_id, submitted_model) = match request.task_id.clone() {
        Some(task_id) => {
            tracing::info!(
                target: "builtin_mcp",
                task_id = %task_id,
                "[iyw-video] resuming an existing Fusion video task"
            );
            (task_id, None)
        }
        None => {
            let (model, model_name) = resolve_model(service, request.model_ref.as_deref()).await?;
            let video_id = submit(service, &request, &model, &model_name).await?;
            (video_id, Some(model_name))
        }
    };
    // 提交之后任何失败都不能把 task_id 吞掉：调用方一旦看不到任务号，
    // 就没法判断该不该重提，重提就是再计一次费。
    let (status, result) = match poll(service, &request, &video_id).await {
        Ok(result) => result,
        Err(error) => {
            return Ok(unfinished(
                &video_id,
                "unknown",
                submitted_model.as_deref(),
                failure_summary(&error),
                "Polling failed after the task was submitted. The task may still be running and billable. Do not submit a new task: report this to the user, or call this tool again with parameters.task_id to continue polling.",
            ));
        }
    };
    let model_name = match submitted_model {
        Some(name) => name,
        None => resumed_model_name(service, &result).await,
    };
    if status != "completed" {
        let guidance = if status == "in_progress" {
            "The task is still running and billable. Do not submit a new task. Call this tool again with parameters.task_id to keep polling, and tell the user it is still in progress."
        } else {
            "The task ended without a video. Do not resubmit automatically: report the failure and ask the user how to proceed."
        };
        return Ok(unfinished(
            &video_id,
            &status,
            Some(&model_name),
            task_error(&result),
            guidance,
        ));
    }
    let destination = video_output_path(&video_id);
    let bytes = match service.download_video(&video_id, &destination).await {
        Ok(bytes) => bytes,
        Err(error) => {
            return Ok(unfinished(
                &video_id,
                "completed",
                Some(&model_name),
                failure_summary(&error),
                "The task completed and is billable, but the video could not be downloaded. Do not submit a new task: report this to the user, or call this tool again with parameters.task_id to retry the download.",
            ));
        }
    };
    let path = destination.to_string_lossy().into_owned();
    let delivery = service
        .deliver(authority, std::slice::from_ref(&path), true, true)
        .await;
    tracing::info!(
        target: "builtin_mcp",
        task_id = %video_id,
        bytes,
        "[iyw-video] downloaded Fusion video result"
    );
    Ok(CallToolResult::structured(json!({
        "object": "video",
        "status": "completed",
        "task_id": video_id,
        "model": model_name,
        "seconds": result.get("seconds").cloned().unwrap_or(Value::Null),
        "size": result.get("size").cloned().unwrap_or(Value::Null),
        "file": path,
        "bytes": bytes,
        "delivery": delivery
    })))
}

/// 提交阶段。失败时还没有任务号，按提交错误原样返回（错误体里带是否可能已提交）。
async fn submit(
    service: &IywGatewayService,
    request: &VideoRequest,
    model: &str,
    model_name: &str,
) -> Result<String, ErrorData> {
    let prompt = request.prompt.as_deref().unwrap_or_default();
    let mut body = Map::new();
    body.insert("model".into(), Value::String(model.to_string()));
    body.insert("prompt".into(), Value::String(prompt.to_string()));
    if let Some(seconds) = request.seconds {
        body.insert("seconds".into(), json!(seconds));
    }
    if let Some(size) = request.size.as_deref() {
        body.insert("size".into(), Value::String(size.to_string()));
    }
    if let Some(reference) = request.input_reference.as_deref() {
        body.insert(
            "input_reference".into(),
            Value::String(reference.to_string()),
        );
    }
    tracing::info!(
        target: "builtin_mcp",
        model = %model_name,
        has_reference = request.input_reference.is_some(),
        seconds = request.seconds.unwrap_or_default(),
        "[iyw-video] submitting Fusion video task"
    );
    let submitted = service
        .submit_video(Value::Object(body))
        .await
        .map_err(|error| {
            super::iyw_image::errors::model_failure(video_failure(error), model_name)
        })?;
    submitted
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| ErrorData::internal_error("the video task response has no task id", None))
}

/// 轮询到终态或等待窗口结束。窗口结束只表示「还没做完」，不算失败。
/// 返回归一化后的状态与原始负载。
async fn poll(
    service: &IywGatewayService,
    request: &VideoRequest,
    video_id: &str,
) -> Result<(String, Value), ErrorData> {
    let deadline = Instant::now() + Duration::from_secs(request.wait_seconds);
    let mut failures = 0_u32;
    loop {
        let payload = match service.query_video(video_id).await {
            Ok(payload) => {
                failures = 0;
                payload
            }
            Err(error) => {
                failures += 1;
                // 4xx（除限流与超时）不是「网络抖一下」：任务不存在、无权访问、参数被拒，
                // 再轮询多少次都是同一个结果。
                if is_fatal_poll_error(&error)
                    || failures >= MAX_POLL_FAILURES
                    || Instant::now() >= deadline
                {
                    return Err(error);
                }
                tracing::warn!(
                    target: "builtin_mcp",
                    task_id = %video_id,
                    failures,
                    "[iyw-video] polling failed; retrying"
                );
                sleep_until(request.poll_seconds, deadline).await;
                continue;
            }
        };
        let status = payload
            .get("status")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default()
            .to_ascii_lowercase();
        match status.as_str() {
            "completed" | "succeeded" | "success" => return Ok(("completed".into(), payload)),
            "failed" | "cancelled" | "canceled" | "error" | "expired" => {
                tracing::warn!(
                    target: "builtin_mcp",
                    task_id = %video_id,
                    status,
                    "[iyw-video] Fusion video task ended without a video"
                );
                return Ok((status, payload));
            }
            _ => {}
        }
        if Instant::now() >= deadline {
            return Ok((
                "in_progress".into(),
                json!({
                    "seconds": payload.get("seconds").cloned().unwrap_or(Value::Null),
                    "progress": payload.get("progress").cloned().unwrap_or(Value::Null)
                }),
            ));
        }
        sleep_until(request.poll_seconds, deadline).await;
    }
}

async fn sleep_until(poll_seconds: f64, deadline: Instant) {
    let remaining = deadline.saturating_duration_since(Instant::now());
    tokio::time::sleep(Duration::from_secs_f64(poll_seconds).min(remaining)).await;
}

/// 轮询遇到明确的客户端错误就停：重试改变不了结果，只会白等到窗口结束。
fn is_fatal_poll_error(error: &ErrorData) -> bool {
    error
        .data
        .as_ref()
        .and_then(|data| data.get("status"))
        .and_then(Value::as_u64)
        .is_some_and(|status| (400..500).contains(&status) && !matches!(status, 408 | 429))
}

/// 共用的错误构造器文案写死了「image」，视频复用它们时把主语换掉，数据字段原样保留。
fn video_failure(mut error: ErrorData) -> ErrorData {
    let message = error
        .message
        .strip_prefix("IYW image ")
        .map(|rest| format!("IYW video {rest}"));
    if let Some(message) = message {
        error.message = message.into();
    }
    error
}

/// 失败结果里只回稳定摘要（错误码 + 状态），完整诊断留在日志里：
/// 共享构造器的文案是给生图写的，直接回显会把「没开始生成」之类的说法带给视频。
fn failure_summary(error: &ErrorData) -> Option<String> {
    let data = error.data.as_ref()?;
    if let Some(code) = data.get("error_code").and_then(Value::as_str) {
        return Some(match data.get("status").and_then(Value::as_u64) {
            Some(status) => format!("{code} (HTTP {status})"),
            None => code.to_string(),
        });
    }
    if data.get("timeout").and_then(Value::as_bool) == Some(true) {
        return Some("request_timeout".into());
    }
    if data.get("connect").and_then(Value::as_bool) == Some(true) {
        return Some("connection_failed".into());
    }
    data.get("status")
        .and_then(Value::as_u64)
        .map(|status| format!("upstream_status_error (HTTP {status})"))
}

/// 任务失败时只取 Fusion 公开错误信封里的 code 与 message，不透传整段对象。
fn task_error(payload: &Value) -> Option<String> {
    let error = payload.get("error")?;
    let message = error
        .get("message")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    match (error.get("code").and_then(Value::as_str), message) {
        (Some(code), Some(message)) => Some(format!("{code}: {message}")),
        (None, Some(message)) => Some(message.to_string()),
        _ => error
            .as_str()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string),
    }
}

/// 续跑时任务只回带模型 ID：按目录换成展示名，目录里查不到就用通用说法，绝不回显 ID。
async fn resumed_model_name(service: &IywGatewayService, payload: &Value) -> String {
    let Some(id) = payload
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return GENERIC_MODEL_NAME.to_string();
    };
    let Ok(catalog) = super::iyw_video_models::load_catalog(service).await else {
        return GENERIC_MODEL_NAME.to_string();
    };
    catalog
        .iter()
        .find(|model| {
            model
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|value| value.eq_ignore_ascii_case(id))
        })
        .map(|model| super::iyw_video_models::display_name(model, &catalog).to_string())
        .unwrap_or_else(|| GENERIC_MODEL_NAME.to_string())
}

/// 没有成片可交付时的统一结果：一定带 task_id 与「不要重提」的指引。
fn unfinished(
    video_id: &str,
    status: &str,
    model_name: Option<&str>,
    error: Option<String>,
    guidance: &str,
) -> CallToolResult {
    CallToolResult::structured(json!({
        "object": "video",
        "status": status,
        "task_id": video_id,
        "model": model_name.unwrap_or(GENERIC_MODEL_NAME),
        "error": error,
        "guidance": guidance
    }))
}

/// 解析提交用的模型。顺序：显式 model_ref → 设置页默认视频模型 → 目录第一条。
///
/// 设置页的「自动选择」落到目录第一条：Fusion 要求提交体里必须带 model，
/// 目录顺序就是平台的优先级顺序，和生图的 auto_priority 语义一致。
async fn resolve_model(
    service: &IywGatewayService,
    requested: Option<&str>,
) -> Result<(String, String), ErrorData> {
    let catalog = super::iyw_video_models::load_catalog(service).await?;
    let candidates = catalog
        .iter()
        .filter(|model| super::iyw_video_models::supports_video(model))
        .map(|model| (model, super::iyw_video_models::model_ref(model)))
        .collect::<Vec<_>>();
    // 停用是全局的：设置页关掉的模型既不能自动选中，也不能靠一个还没过期的引用提交。
    let availability = model_availability::current();
    let models = candidates
        .iter()
        .filter(|(model, _)| {
            !model
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| availability.is_disabled(ModelKind::Video, id))
        })
        .map(|(model, reference)| (*model, reference.clone()))
        .collect::<Vec<_>>();
    if models.is_empty() {
        let message = if candidates.is_empty() {
            "No video model is available for this account. Do not retry with the same request."
        } else {
            "Every video model is disabled in Settings. No task was submitted. Report this to the user instead of retrying."
        };
        return Err(ErrorData::invalid_request(
            message,
            Some(json!({"code": "video_model_unavailable", "execution_status": "not_started"})),
        ));
    }
    let selected = |model: &Value| {
        (
            model
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            super::iyw_video_models::display_name(model, &catalog).to_string(),
        )
    };
    if let Some(reference) = requested {
        if !super::iyw_video_models::is_model_ref(reference) {
            return Err(invalid(
                "parameters.model must be an opaque model_ref from list_iyw_video_models, or omitted to use the configured default video model. Raw model IDs and display names are rejected",
            ));
        }
        let enabled_hit = models
            .iter()
            .find(|(_, candidate)| candidate.as_deref() == Some(reference))
            .map(|(model, _)| *model);
        if let Some(model) = enabled_hit {
            return Ok(selected(model));
        }
        // 引用还在、模型却被停用了：说清楚原因，模型侧才知道该换模型而不是重试。
        if candidates
            .iter()
            .any(|(_, candidate)| candidate.as_deref() == Some(reference))
        {
            return Err(invalid(
                "parameters.model was disabled by the user in Settings. No task was submitted. Select another model_ref from list_iyw_video_models, or omit parameters.model to use the configured default video model",
            ));
        }
        return Err(invalid(
            "parameters.model is unavailable. Refresh list_iyw_video_models once and select its current model_ref; never use a raw model ID or display name",
        ));
    }
    if let Some(preferred) = availability.effective_default(ModelKind::Video) {
        let hit = models
            .iter()
            .find(|(model, _)| {
                model
                    .get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| id.eq_ignore_ascii_case(preferred.trim()))
            })
            .map(|(model, _)| *model);
        if let Some(model) = hit {
            return Ok(selected(model));
        }
        tracing::warn!(
            target: "builtin_mcp",
            "[iyw-video] configured default video model is not in the catalog; falling back to the catalog order"
        );
    }
    Ok(selected(models[0].0))
}

/// 成品落到本机视频目录，再由交付层登记成会话成果。
fn video_output_path(video_id: &str) -> std::path::PathBuf {
    let name: String = video_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .take(96)
        .collect();
    crate::paths::iyw_claw_home_dir()
        .join("videos")
        .join(format!("{name}.mp4"))
}

fn invalid(message: impl Into<String>) -> ErrorData {
    tracing::warn!(
        target: "builtin_mcp",
        execution_status = "not_started",
        "[iyw-video] request rejected before submission"
    );
    ErrorData::invalid_params(
        message.into(),
        Some(json!({
            "code": "video_invalid_request",
            "execution_status": "not_started"
        })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_ok(arguments: Value) -> VideoRequest {
        parse(arguments).expect("arguments should be accepted")
    }

    #[test]
    fn new_task_requires_a_prompt() {
        assert!(parse(json!({"parameters": {}})).is_err());
        assert!(parse(json!({"prompt": "   "})).is_err());
        assert!(parse_ok(json!({"prompt": " a cat "})).prompt.as_deref() == Some("a cat"));
    }

    #[test]
    fn resuming_rejects_every_submission_parameter() {
        assert!(parse(json!({"prompt": "a cat", "parameters": {"task_id": "task_1"}})).is_err());
        assert!(parse(json!({"parameters": {"task_id": "task_1", "seconds": 5}})).is_err());
        assert!(
            parse(json!({"parameters": {"task_id": "task_1", "model": "video_model_00"}})).is_err()
        );
        assert!(
            parse_ok(json!({"parameters": {"task_id": "task_1"}}))
                .task_id
                .as_deref()
                == Some("task_1")
        );
    }

    #[test]
    fn task_id_cannot_point_at_another_path() {
        assert!(is_task_id("task_abc-123"));
        assert!(is_task_id("388012345678920110"));
        assert!(!is_task_id("../models"));
        assert!(!is_task_id("task.abc"));
        assert!(!is_task_id("task/1"));
        assert!(!is_task_id(""));
        assert!(!is_task_id(&"x".repeat(MAX_TASK_ID_LENGTH + 1)));
    }

    #[test]
    fn poll_failures_stop_on_client_errors() {
        let fatal = ErrorData::internal_error(
            "x",
            Some(json!({"error_code": "video_not_found", "status": 404})),
        );
        assert!(is_fatal_poll_error(&fatal));
        let transient = ErrorData::internal_error(
            "x",
            Some(json!({"error_code": "upstream_error", "status": 503})),
        );
        assert!(!is_fatal_poll_error(&transient));
        let throttled =
            ErrorData::internal_error("x", Some(json!({"error_code": "busy", "status": 429})));
        assert!(!is_fatal_poll_error(&throttled));
        assert!(!is_fatal_poll_error(&ErrorData::internal_error("x", None)));
    }

    #[test]
    fn failure_summary_only_reports_stable_fields() {
        let error = ErrorData::internal_error(
            "IYW image request failed (video_not_found); 视频任务不存在",
            Some(json!({"error_code": "video_not_found", "status": 404})),
        );
        assert_eq!(
            failure_summary(&error).as_deref(),
            Some("video_not_found (HTTP 404)")
        );
        assert_eq!(failure_summary(&ErrorData::internal_error("x", None)), None);
    }

    #[test]
    fn video_failures_do_not_call_themselves_images() {
        let error = video_failure(ErrorData::internal_error(
            "IYW image request failed (model_not_found); unavailable",
            None,
        ));
        assert_eq!(
            error.message,
            "IYW video request failed (model_not_found); unavailable"
        );
    }

    #[test]
    fn wait_window_is_clamped_to_the_download_allowance() {
        let request = parse_ok(json!({"prompt": "a cat", "wait": {"timeoutSeconds": 99999}}));
        assert_eq!(request.wait_seconds, MAX_WAIT_SECONDS);
        let short = parse_ok(json!({"prompt": "a cat", "wait": {"timeoutSeconds": 1}}));
        assert_eq!(short.wait_seconds, DEFAULT_WAIT_SECONDS);
    }

    #[test]
    fn unfinished_results_always_carry_the_task_id() {
        let result = unfinished("task_1", "in_progress", None, None, "guidance");
        let structured = result.structured_content.expect("structured payload");
        assert_eq!(structured["task_id"], "task_1");
        assert_eq!(structured["model"], GENERIC_MODEL_NAME);
    }
}
