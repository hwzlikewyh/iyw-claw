use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) const STATES: [(&str, &str, u32); 4] = [
    ("in_progress", "进行中", 0xfacc15),
    ("pending_review", "待复查", 0x3b82f6),
    ("completed", "已完成", 0x22c55e),
    ("cancelled", "已取消", 0xef4444),
];
pub(super) const AGENTS: [(&str, &str); 13] = [
    ("codex", "星河"),
    ("hermes", "赫尔墨斯"),
    ("open_code", "云舟"),
    ("open_claw", "开放之爪"),
    ("code_buddy", "青岚"),
    ("claude_code", "远山"),
    ("gemini", "流光"),
    ("cline", "逐风"),
    ("kimi_code", "月白"),
    ("pi", "墨川"),
    ("grok", "知微"),
    ("cursor", "Cursor"),
    ("deepseek", "DeepSeek Harness"),
];
impl Manager {
    pub(super) fn agent_name<'a>(&'a self, key: &'a str) -> &'a str {
        AGENTS
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, name)| *name)
            .or_else(|| {
                self.agents
                    .iter()
                    .find(|(k, _)| k == key)
                    .map(|(_, name)| name.as_str())
            })
            .unwrap_or(key)
    }
}
impl Row {
    pub(super) fn title(&self) -> &str {
        self.chat
            .title
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("未命名会话")
    }
}
pub(super) fn relative_time(iso: &str) -> String {
    let Some(seconds) = utc_seconds(iso) else {
        return String::new();
    };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let minutes = (now - seconds).max(0) / 60;
    match minutes {
        0 => "now".into(),
        1..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        1440..43200 => format!("{}d", minutes / 1440),
        43200..518400 => format!("{}mo", minutes / 43200),
        _ => format!("{}y", minutes / 518400),
    }
}
// DateTime<Utc> 从服务端序列化为 RFC 3339，复用 GPUI 日历的日期校验。
fn utc_seconds(iso: &str) -> Option<i64> {
    use gpui_kit::base::Date;
    let (date, time) = iso.split_once('T')?;
    let Date::Single(Some(day)) = Date::Single(Some(date.parse().ok()?)) else {
        return None;
    };
    let zone = time.find(['Z', '+', '-'])?;
    let (time, offset) = time.split_at(zone);
    let mut parts = time.split(':');
    let h = parts.next()?.parse().ok()?;
    let m = parts.next()?.parse().ok()?;
    let s = parts.next()?.split('.').next()?.parse().ok()?;
    let correction = if offset == "Z" {
        0
    } else {
        let sign = if offset.starts_with('-') { -1 } else { 1 };
        let (h, m) = offset.get(1..)?.split_once(':')?;
        sign * (h.parse::<i64>().ok()? * 3600 + m.parse::<i64>().ok()? * 60)
    };
    if !(0..24).contains(&h) || !(0..60).contains(&m) || !(0..60).contains(&s) {
        return None;
    }
    Some(
        day.at(h, m, s, 0)
            .in_tz("UTC")
            .ok()?
            .timestamp()
            .as_second()
            - correction,
    )
}
