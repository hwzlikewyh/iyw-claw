use super::*;

pub(super) fn presentation(snapshot: &Value, awaiting: bool) -> (String, String, String) {
    if snapshot["status"] == "connecting" {
        return (
            "正在初始化对话环境".into(),
            "正在准备会话与连接。".into(),
            String::new(),
        );
    }
    if awaiting {
        return (
            "等待你的操作".into(),
            "等待你的回答或确认，之后继续处理。".into(),
            String::new(),
        );
    }
    let activity = &snapshot["activity"];
    if activity["retrying_since"].is_string() {
        return retry(activity);
    }
    let active = snapshot["active_tool_calls"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .find(|t| {
            matches!(
                t["status"].as_str(),
                Some("in_progress" | "inprogress" | "pending")
            )
        });
    if let Some(tool) = active {
        return tool_presentation(tool);
    }

    let process = activity["processes"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|p| p["status"] == "running" && p["turn_generation"] == activity["turn_generation"]);
    if process {
        return (
            "命令执行中".into(),
            "命令已提交，正在等待执行结果。".into(),
            String::new(),
        );
    }
    content_presentation(snapshot)
}
fn retry(activity: &Value) -> (String, String, String) {
    let label = activity["retry_attempt"]
        .as_u64()
        .zip(activity["retry_max_attempts"].as_u64())
        .map(|(a, m)| format!("正在重试（第 {a}/{m} 次）"))
        .unwrap_or_else(|| "遇到问题，正在重试".into());
    let detail = match activity["retry_reason"].as_str() {
        Some("emptyStreamTimeout") => crate::request_retry::empty_stream_message(),
        Some("streamDisconnected") => "模型服务中途断开",
        Some("rateLimited") => "模型服务繁忙（限流）",
        Some("serverError") => "模型服务暂时不可用",
        Some("networkError") => "模型请求中断",
        _ => "当前请求遇到问题，正在重新尝试。",
    };
    (label, detail.into(), String::new())
}
pub(super) fn elapsed(duration: Duration) -> String {
    format!("本轮耗时 {}", elapsed_label(duration))
}

pub(crate) fn elapsed_label(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h} 小时 {m} 分钟 {s} 秒")
    } else if m > 0 {
        format!("{m} 分钟 {s} 秒")
    } else {
        format!("{s} 秒")
    }
}

fn tool_presentation(tool: &Value) -> (String, String, String) {
    let step = crate::process_data::Step::tool(
        String::new(),
        (
            tool["label"].as_str().unwrap_or("调用工具"),
            &tool["input"],
            &tool["meta"],
        ),
        tool["status"].as_str().unwrap_or("pending"),
    );
    let pending = tool["status"] == "pending";
    (
        format!(
            "{}：{}",
            if pending {
                "正在调用工具"
            } else {
                "工具执行中"
            },
            step.title
        ),
        if pending {
            "正在准备工具调用。".into()
        } else {
            "工具正在处理请求，返回后继续。".into()
        },
        step.title,
    )
}

fn content_presentation(snapshot: &Value) -> (String, String, String) {
    let activity = &snapshot["activity"];
    let latest = [
        "text_at",
        "thinking_at",
        "tool_output_at",
        "tool_started_at",
    ]
    .iter()
    .filter_map(|key| millis(&activity[*key]).map(|time| (*key, time)))
    .max_by_key(|(_, time)| *time)
    .map(|(key, _)| key);
    let kind = latest.unwrap_or_else(|| {
        snapshot["live_message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .find(|b| {
                b["kind"] != "text" || b["text"].as_str().is_some_and(|t| !t.trim().is_empty())
            })
            .and_then(|b| b["kind"].as_str())
            .unwrap_or("")
    });
    let (phase, detail) = match kind {
        "text_at" | "text" => ("正在整理回复", "正在整理本轮回复。"),
        "thinking_at" | "thinking" | "plan" => ("正在思考", "正在梳理问题和接下来的处理思路。"),
        "tool_output_at" | "tool_started_at" | "tool_call_ref" => {
            ("工作中", "已收到模型响应，正在继续处理本轮任务。")
        }
        _ => ("等待模型响应", "消息已发出，正在等待模型返回。"),
    };
    (phase.into(), detail.into(), String::new())
}
