use std::time::Duration;

use rmcp::ErrorData;
use serde_json::{json, Map, Value};

pub(super) const DEFAULT_MCP_CALL_TIMEOUT: Duration = Duration::from_secs(60);
pub(super) const MCP_CLEANUP_TIMEOUT: Duration = Duration::from_secs(5);

const REMOTE_DIRECTORY_TIMEOUT: Duration = Duration::from_secs(10);
const REMOTE_INVOKE_TIMEOUT: Duration = Duration::from_secs(120);
const IMAGE_TIMEOUT: Duration = Duration::from_secs(600);
/// 视频比图片慢一个量级：MCP 请求最多三十分钟，其中最后十分钟留给下载成片，
/// 轮询窗口（`wait.timeoutSeconds`）的上限直接取 [`super::iyw_video::MAX_WAIT_SECONDS`]。
const VIDEO_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const VIDEO_DOWNLOAD_ALLOWANCE: Duration = Duration::from_secs(10 * 60);
const INTERACTION_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const CONNECTOR_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const FETCH_MAX_TIMEOUT_SECONDS: u64 = 900;

pub(super) fn timeout_for(tool_name: &str, arguments: Option<&Map<String, Value>>) -> Duration {
    let name = tool_name.to_ascii_lowercase();
    if name.ends_with("search_iyw_capabilities") || name.ends_with("read_iyw_capability") {
        return REMOTE_DIRECTORY_TIMEOUT;
    }
    if name.ends_with("invoke_iyw_capability") || name.contains("iyw_remote_") {
        if let Some(timeout) = arguments
            .and_then(|args| args.get("capability_id"))
            .and_then(Value::as_str)
            .and_then(crate::plugin_runtime::native_compat::capability_timeout)
        {
            return timeout;
        }
        return REMOTE_INVOKE_TIMEOUT;
    }
    if name.ends_with("generate_iyw_image") {
        let timeout = image_timeout(arguments);
        return with_confirmation(timeout, arguments.is_some_and(has_premium_video));
    }
    if name.ends_with("generate_iyw_video") || name.ends_with("list_iyw_video_models") {
        return video_timeout(name.ends_with("generate_iyw_video"), arguments);
    }
    if name.ends_with("upload_iyw_file") {
        return UPLOAD_TIMEOUT;
    }
    if name.ends_with("manage_iyw_connectors") || name.ends_with("manage_iyw_extensions") {
        return CONNECTOR_TIMEOUT;
    }
    if name.ends_with("fetch_iyw_url") {
        let timeout = fetch_timeout(arguments);
        return with_confirmation(timeout, arguments.is_some_and(premium_fetch));
    }
    if name.ends_with("ask_user_question") || name.ends_with("show_interactive_html") {
        return INTERACTION_TIMEOUT;
    }
    DEFAULT_MCP_CALL_TIMEOUT
}

fn with_confirmation(timeout: Duration, required: bool) -> Duration {
    if required {
        timeout.saturating_add(INTERACTION_TIMEOUT)
    } else {
        timeout
    }
}

fn premium_fetch(args: &Map<String, Value>) -> bool {
    use super::iyw_video_policy::{premium_request, video_endpoint, VideoEndpoint};
    let url = args
        .get("url")
        .and_then(Value::as_str)
        .and_then(|raw| reqwest::Url::parse(raw).ok());
    match url.as_ref().and_then(video_endpoint) {
        Some(VideoEndpoint::Commerce) => args
            .get("body")
            .and_then(Value::as_object)
            .is_some_and(premium_request),
        Some(VideoEndpoint::Fusion) => true,
        None => false,
    }
}

fn has_premium_video(args: &Map<String, Value>) -> bool {
    fn entries<'a>(
        value: &'a Map<String, Value>,
        key: &str,
    ) -> impl Iterator<Item = &'a Map<String, Value>> {
        value
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_object)
    }
    std::iter::once(args)
        .chain(entries(args, "requests"))
        .flat_map(|item| std::iter::once(item).chain(entries(item, "fallbacks")))
        .any(|request| {
            request.get("type").and_then(Value::as_str) == Some("video")
                && request
                    .get("parameters")
                    .and_then(Value::as_object)
                    .is_some_and(super::iyw_video_policy::premium_request)
        })
}

fn image_timeout(arguments: Option<&Map<String, Value>>) -> Duration {
    let Some(arguments) = arguments else {
        return IMAGE_TIMEOUT;
    };
    let requested = arguments
        .get("wait")
        .and_then(Value::as_object)
        .and_then(|wait| wait.get("timeoutSeconds"))
        .and_then(Value::as_u64)
        .or_else(|| {
            arguments
                .get("wait")
                .and_then(Value::as_object)
                .and_then(|wait| wait.get("timeout_seconds"))
                .and_then(Value::as_u64)
        });
    Duration::from_secs(
        requested
            .filter(|seconds| *seconds > 0)
            .unwrap_or(IMAGE_TIMEOUT.as_secs()),
    )
}

/// 视频工具的 MCP 请求上限 = 轮询窗口 + 下载余量，且不超过 [`VIDEO_TIMEOUT`]。
/// 目录查询是只读的小请求，别跟着视频一起等半小时。
fn video_timeout(generating: bool, arguments: Option<&Map<String, Value>>) -> Duration {
    if !generating {
        return REMOTE_DIRECTORY_TIMEOUT;
    }
    let requested = arguments
        .and_then(|args| args.get("wait"))
        .and_then(Value::as_object)
        .and_then(|wait| wait.get("timeoutSeconds"))
        .and_then(Value::as_u64)
        .filter(|seconds| (30..=super::iyw_video::MAX_WAIT_SECONDS).contains(seconds))
        .unwrap_or(super::iyw_video::MAX_WAIT_SECONDS);
    (Duration::from_secs(requested) + VIDEO_DOWNLOAD_ALLOWANCE).min(VIDEO_TIMEOUT)
}

fn fetch_timeout(arguments: Option<&Map<String, Value>>) -> Duration {
    let requested = arguments
        .and_then(|args| args.get("timeout_seconds"))
        .and_then(Value::as_u64)
        .filter(|seconds| (1..=FETCH_MAX_TIMEOUT_SECONDS).contains(seconds));
    Duration::from_secs(requested.unwrap_or(DEFAULT_MCP_CALL_TIMEOUT.as_secs()))
}

pub(super) fn timeout_error(
    connection_id: &str,
    tool_name: &str,
    timeout: Duration,
    cleanup_completed: bool,
) -> ErrorData {
    tracing::warn!(
        target: "builtin_mcp",
        connection_id,
        tool = tool_name,
        timeout_ms = timeout.as_millis(),
        cleanup_completed,
        "MCP tool request exceeded its deadline"
    );
    ErrorData::internal_error(
        format!(
            "MCP tool request timed out after {} seconds",
            timeout.as_secs()
        ),
        Some(json!({
            "code": "MCP_TIMEOUT",
            "execution_status": "unknown",
            "retryable": false,
            "effectMayHaveOccurred": true,
            "cleanup": if cleanup_completed { "completed" } else { "timed_out" },
            "timeout_seconds": timeout.as_secs(),
        })),
    )
}

pub(super) fn cancelled_error(reason: &'static str) -> ErrorData {
    ErrorData::invalid_request(
        reason,
        Some(json!({
            "code": "MCP_CANCELLED",
            "execution_status": "unknown",
            "retryable": false,
            "effectMayHaveOccurred": true,
        })),
    )
}
