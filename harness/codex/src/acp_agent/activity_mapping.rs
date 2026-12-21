use serde_json::{json, Value};

use super::acp_mapping::Update;

pub(super) fn observation(method: &str, params: &Value) -> Option<Update> {
    let activity = match method {
        "item/commandExecution/terminalInteraction" => {
            if params.get("stdin")?.as_str()? != "" {
                return None;
            }
            json!({
                "kind": "terminal_poll",
                "item_id": params.get("itemId")?.as_str()?,
                "process_id": params.get("processId")?.as_str()?,
            })
        }
        "error" if params.get("willRetry")?.as_bool()? => {
            let error = params.get("error");
            let detail = error
                .and_then(|error| {
                    error
                        .get("additionalDetails")
                        .and_then(Value::as_str)
                        .or_else(|| error.get("message").and_then(Value::as_str))
                })
                .map(crate::diagnostics::safe_detail);
            let mut retry = json!({ "kind": "retry", "detail": detail });
            if let Some((attempt, max, retry_at, reason)) = error
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .and_then(timeout_progress)
            {
                retry["attempt"] = json!(attempt);
                retry["max_attempts"] = json!(max);
                retry["retry_at"] = json!(retry_at);
                retry["reason"] = json!(retry_reason(reason, detail.as_deref()));
            }
            if detail
                .as_deref()
                .is_some_and(|value| value.starts_with("[windows_loopback_connect_timeout] "))
            {
                retry["reason"] = json!("windowsLoopbackConnectTimeout");
            }
            retry
        }
        _ => return None,
    };
    Some(Update {
        method: "session_info_update",
        params: json!({ "_meta": { "iyw": { "activity": activity } } }),
    })
}

// 只接收内核显式公布的可见重试；首轮静默重试不会产生 willRetry 事件。
fn timeout_progress(message: &str) -> Option<(u32, u32, &str, &str)> {
    let (progress, details) = message.strip_prefix("Reconnecting... ")?.split_once(" (")?;
    let (reason, time) = details.strip_suffix(')')?.split_once(", retry at ")?;
    if !matches!(reason, "HTTP 504" | "empty stream") {
        return None;
    }
    let (attempt, max) = progress.split_once('/')?;
    let (attempt, max) = (attempt.parse().ok()?, max.parse().ok()?);
    (attempt > 0 && attempt <= max).then_some((attempt, max, time, reason))
}

fn retry_reason(reason: &str, detail: Option<&str>) -> String {
    if reason == "empty stream" {
        return "emptyStreamTimeout".to_owned();
    }
    let request_id = detail
        .and_then(|text| text.split_once("request id: ")?.1.split_whitespace().next())
        .filter(|id| id.len() == 36 && id.bytes().all(|ch| ch.is_ascii_hexdigit() || ch == b'-'));
    request_id.map_or_else(|| reason.to_owned(), |id| format!("{reason} · ID {id}"))
}
