//! Fusion 渠道目录只使用同一个账号和模型响应下发的可手选条目。
use super::{route_groups, route_selection::RouteSelection};
use serde_json::{json, Value};

const MAX_LABEL: usize = 100;

fn channel_id(value: &Value) -> Option<String> {
    let id = match value {
        Value::String(raw) => raw.parse::<i64>().ok()?,
        Value::Number(number) => number.as_i64()?,
        _ => return None,
    };
    (id > 0).then(|| id.to_string())
}

fn selectable(item: &Value) -> bool {
    item["clientSelectable"] == true
        && item["circuitOpen"] != true
        && matches!(item["status"].as_str(), Some("ok" | "warn"))
}

fn option(item: &Value, index: usize) -> Option<Value> {
    let id = channel_id(&item["id"])?;
    let name: String = item["name"]
        .as_str()
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_LABEL)
        .collect();
    let name = if name.is_empty() || name == id || name == format!("渠道 {id}") {
        format!("渠道 {}", index + 1)
    } else {
        name
    };
    let multiplier = item["multiplier"].as_f64().filter(|n| *n >= 0.0);
    let latency = item["latencyMs"].as_u64().filter(|ms| *ms > 0);
    Some(
        json!({"id":id, "name":name, "status":item["status"], "multiplier":multiplier, "latencyMs":latency}),
    )
}

pub(crate) fn options(payload: &Value, model: &str) -> Vec<Value> {
    let models = payload["channel_options"]["models"].as_array();
    let Some(item) = models
        .into_iter()
        .flatten()
        .find(|item| item["model"] == model)
    else {
        return Vec::new();
    };
    item["channels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| selectable(row))
        .enumerate()
        .filter_map(|(i, row)| option(row, i))
        .collect()
}

// 每次确认和定时启动时校验目录。执行阶段拒绝非法标识，禁止将指定渠道静默降级为自动选择。
pub(crate) fn selection(model: &str, channel: &str) -> Option<RouteSelection> {
    if channel.is_empty() {
        return Some(RouteSelection::default());
    }
    if route_groups::is_route_group_model(model) || channel_id(&json!(channel))? != channel {
        return None;
    }
    Some(RouteSelection {
        channel: Some(channel.into()),
    })
}
