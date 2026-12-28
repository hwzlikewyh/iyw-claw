use super::*;
pub(crate) fn date(v: &Value) -> String {
    let Some(iso) = v.as_str() else {
        return "—".into();
    };
    let Some(t) = crate::relative_time::MessageTime::parse(iso, true) else {
        return iso.into();
    };
    local_date(t.millis).unwrap_or_else(|| iso.into())
}
fn local_date(millis: i64) -> Option<String> {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    let gpui_kit::base::Date::Single(Some(day)) =
        gpui_kit::base::Date::Single(Some("1970-01-01".parse().ok()?))
    else {
        return None;
    };
    let reference = day
        .to_datetime("00:00:00".parse().ok()?)
        .in_tz("UTC")
        .ok()?;
    let delta = Duration::from_millis(millis.unsigned_abs());
    let instant = if millis < 0 {
        UNIX_EPOCH.checked_sub(delta)?
    } else {
        UNIX_EPOCH.checked_add(delta)?
    };
    fn local<T: TryFrom<SystemTime>>(instant: SystemTime, _: T) -> Option<T> {
        T::try_from(instant).ok()
    }
    Some(
        local(instant, reference)?
            .strftime("%-m月%-d日 %H:%M")
            .to_string(),
    )
}
pub(crate) fn schedule(cron: &str) -> String {
    match cron {
        "0 9 * * 1-5" => "工作日 9:00".into(),
        "0 9 * * *" => "每天 9:00".into(),
        "" => "手动运行".into(),
        other => format!("自定义计划 · {other}"),
    }
}
pub(super) fn status(run: &Value) -> (&'static str, u32) {
    match s(run, "status") {
        "succeeded" => ("✓ 成功", 0x059669),
        "failed" => ("失败", 0xdc2626),
        "running" => ("运行中", 0x2563eb),
        "cancelled" => ("已取消", 0x737373),
        "skipped" => ("已跳过", 0x737373),
        _ => ("—", 0x737373),
    }
}
pub(super) fn duration(run: &Value) -> String {
    let from = crate::relative_time::MessageTime::parse(s(run, "started_at"), false);
    let to = crate::relative_time::MessageTime::parse(s(run, "ended_at"), false);
    from.zip(to)
        .map(|(a, b)| {
            let seconds = ((b.millis - a.millis).max(0) + 500) / 1000;
            if seconds >= 60 {
                format!("{}m {}s", seconds / 60, seconds % 60)
            } else {
                format!("{seconds}s")
            }
        })
        .unwrap_or_else(|| "—".into())
}
pub(super) fn notification(run: &Value) -> Option<String> {
    let notification = run["notification_status"].as_str().map(|status| {
        format!(
            "{} · {}",
            s(run, "notification_channel_name"),
            match status {
                "sent" => "通知已发送",
                "failed" => "通知发送失败",
                "sending" => "正在发送通知",
                _ => "通知待发送",
            }
        )
    });
    notification
}

pub(super) fn run_error(message: &str) -> String {
    let labels = &crate::native_language::active_catalog()["Automations"];
    let lower = message.to_ascii_lowercase();
    let prefix = "selected model '";
    let suffix = "' is unavailable or was not confirmed by the agent.";
    if let Some(start) = lower.find(prefix).map(|at| at + prefix.len()) {
        if let Some(end) = lower[start..].find(suffix) {
            let model = &message[start..start + end];
            if !model.is_empty() && !model.contains(['\'', '\r', '\n']) {
                return labels["modelUnavailable"].as_str().unwrap_or(message).replace("{model}", model);
            }
        }
    }
    let key = match message {
        "interrupted by restart" => "runInterruptedByRestart",
        "agent cancelled or refused" | "connection closed before turn completion" => "runEndedWithoutReason",
        _ if message.contains("agent process exited unexpectedly") => "agentStartFailed",
        _ => return message.to_owned(),
    };
    labels[key].as_str().unwrap_or(message).to_owned()
}
