use crate::relative_time::MessageTime;
use serde_json::Value;

pub(super) const TOKEN_FIELDS: [(&str, &str, u32); 4] = [
    ("input_tokens", "输入", 0x2b7fff),
    ("output_tokens", "输出", 0x00bc7d),
    ("cache_read_input_tokens", "缓存读取", 0xfe9a00),
    ("cache_creation_input_tokens", "缓存写入", 0xff2056),
];
/// 与原前端 applyBackendConsumption 一致，仅信任此次查询返回的会话账单。
pub(crate) fn history_stats(page: &Value) -> Value {
    let mut stats = page["session_stats"].clone();
    if !stats.is_object() {
        stats = serde_json::json!({"total_usage":null, "total_duration_ms":0});
    }
    // 详情和用量列表只显示金额与确认状态，不为每个标签保留逐请求账单。
    let cost = &page["backend_consumption"]["session"];
    stats["confirmed_consumption"] = serde_json::json!({
        "amount": cost["amount"],
        "state": cost["state"].as_str().unwrap_or("unavailable"),
    });
    stats
}

pub(crate) fn needs_points(summary: &Value, stats: &Value) -> bool {
    if stats["confirmed_consumption"]["state"] == "confirmed"
        && !stats["confirmed_consumption"]["amount"].is_null()
    {
        return false;
    }
    matches!(summary["agent_type"].as_str(), Some("codex" | "claude_code"))
        || stats["total_usage"]["estimated_points"].is_null()
}

pub(crate) fn total(stats: &Value) -> Option<u64> {
    stats["total_tokens"].as_u64().or_else(|| {
        let usage = stats["total_usage"].as_object()?;
        TOKEN_FIELDS.iter().try_fold(0u64, |sum, (key, _, _)| {
            sum.checked_add(usage.get(*key)?.as_u64()?)
        })
    })
}
pub(crate) fn tokens(value: u64) -> String {
    let (unit, suffix) = if value >= 1_000_000 {
        (1_000_000u128, "M")
    } else {
        (1000, "K")
    };
    let milli = (u128::from(value) * 1000 + unit / 2) / unit;
    let whole = grouped(milli / 1000);
    let fraction = format!("{:03}", milli % 1000);
    let fraction = fraction.trim_end_matches('0');
    if fraction.is_empty() {
        format!("{whole}{suffix}")
    } else {
        format!("{whole}.{fraction}{suffix}")
    }
}
fn grouped(value: u128) -> String {
    let text = value.to_string();
    let mut result = String::new();
    for (index, ch) in text.char_indices() {
        if index != 0 && (text.len() - index) % 3 == 0 {
            result.push(',');
        }
        result.push(ch);
    }
    result
}
fn amount(value: &Value) -> Option<(bool, String)> {
    let number = value
        .as_str()
        .map(|s| s.to_owned())
        .or_else(|| value.as_f64().filter(|n| *n >= 0.).map(|v| v.to_string()))?;
    let (whole, fraction) = number.split_once('.').unwrap_or((&number, ""));
    if whole.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
        || fraction.len() > 18
    {
        return None;
    }
    let whole: u128 = whole.parse().ok()?;
    let zero = whole == 0 && fraction.bytes().all(|b| b == b'0');
    let digits = |i: usize| fraction.as_bytes().get(i).copied().unwrap_or(b'0') - b'0';
    let cents = digits(0) * 10 + digits(1);
    if !zero && whole == 0 && cents == 0 {
        return Some((false, "<0.01".into()));
    }
    let cents = cents + u8::from(digits(2) >= 5);
    let mut text = grouped(whole.checked_add(u128::from(cents / 100))?);
    let decimals = format!("{:02}", cents % 100);
    let decimals = decimals.trim_end_matches('0');
    if !decimals.is_empty() {
        text.push('.');
        text.push_str(decimals);
    }
    Some((zero, text))
}
pub(crate) fn points(stats: &Value, include_estimate: bool) -> String {
    let cost = &stats["confirmed_consumption"];
    let value = amount(&cost["amount"]).or_else(|| {
        include_estimate
            .then(|| amount(&stats["total_usage"]["estimated_points"]))
            .flatten()
    });
    match value {
        Some((true, _)) if cost["state"].as_str().is_some_and(|s| s != "confirmed") => {
            "统计中".into()
        }
        Some((_, text)) => format!("{text} 点"),
        None => "统计中".into(),
    }
}
pub(super) fn duration(summary: &Value, stats: &Value) -> String {
    let delta = || {
        if summary["status"] != "completed" {
            return None;
        }
        let ms = |key: &str| MessageTime::parse(summary[key].as_str()?, false).map(|t| t.millis);
        ms("updated_at")?.checked_sub(ms("created_at")?)
    };
    let Some(ms) = stats["total_duration_ms"]
        .as_i64()
        .filter(|n| *n > 0)
        .or_else(delta)
        .filter(|n| *n > 0)
    else {
        return "—".into();
    };
    if ms < 1000 {
        return format!("{ms}ms");
    }
    let (unit, suffix) = if ms < 60_000 {
        (1000., "s")
    } else if ms < 3_600_000 {
        (60_000., "m")
    } else {
        (3_600_000., "h")
    };
    format!(
        "{}{suffix}",
        format!("{:.1}", ms as f64 / unit).trim_end_matches(".0")
    )
}
pub(super) fn percent(stats: &Value) -> Option<f64> {
    stats["context_window_usage_percent"]
        .as_f64()
        .or_else(|| {
            let max = stats["context_window_max_tokens"]
                .as_f64()
                .filter(|n| *n > 0.)?;
            Some(stats["context_window_used_tokens"].as_f64()? * 100. / max)
        })
        .map(|n| n.clamp(0., 100.))
}
