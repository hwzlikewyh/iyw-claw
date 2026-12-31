//! 路由组作为模型名（`route-group:<id>`）的本地快照。
//!
//! 路由组随模型目录接口（`/v1/models`）一并下发。选中路由组后请求模型名就是
//! `route-group:<id>`，实际用哪个成员模型与渠道由 Fusion 决定；本地网关只把组名
//! 当模型名转发，不做能力校验，也不为它生成上下文预算。
use std::sync::{OnceLock, RwLock};

use axum::http::HeaderMap;
use serde_json::Value;

/// 与 Fusion 的 `relay.RouteGroupModelPrefix` 保持一致。
pub(crate) const ROUTE_GROUP_MODEL_PREFIX: &str = "route-group:";

/// Fusion 在响应头回传本次请求实际使用的模型；路由组按组内策略选路，
/// 客户端只有从这里才知道这一轮真正用的是哪个模型。
pub(crate) const RESPONSE_MODEL_HEADER: &str = "x-iyw-model";

const MAX_GROUPS: usize = 64;
const MAX_NAME_BYTES: usize = 120;
const MAX_HEADER_VALUE_BYTES: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RouteGroupOption {
    /// 模型名本身，例如 `route-group:7`。
    pub(crate) value: String,
    /// 界面上显示的组名。
    pub(crate) name: String,
}

/// 目录接口是否已经下发过路由组。快照只在进程内维护，重启后要先等目录刷新；
/// 在那之前不能把已保存的路由组选择判成不可用。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Snapshot {
    loaded: bool,
    groups: Vec<RouteGroupOption>,
}

fn state() -> &'static RwLock<Snapshot> {
    static STATE: OnceLock<RwLock<Snapshot>> = OnceLock::new();
    STATE.get_or_init(|| RwLock::new(Snapshot::default()))
}

/// 解析模型名里的路由组 id；不是路由组模型名时返回 `None`。
pub(crate) fn parse_route_group_model(model: &str) -> Option<i64> {
    let trimmed = model.trim();
    let suffix = trimmed
        .get(..ROUTE_GROUP_MODEL_PREFIX.len())
        .filter(|prefix| prefix.eq_ignore_ascii_case(ROUTE_GROUP_MODEL_PREFIX))
        .and_then(|_| trimmed.get(ROUTE_GROUP_MODEL_PREFIX.len()..))?;
    suffix.trim().parse::<i64>().ok().filter(|id| *id > 0)
}

pub(crate) fn is_route_group_model(model: &str) -> bool {
    parse_route_group_model(model).is_some()
}

/// 当前账号已开启的路由组，按模型目录接口返回的顺序。
pub(crate) fn options() -> Vec<RouteGroupOption> {
    state().read().map(|value| value.groups.clone()).unwrap_or_default()
}

/// 目录接口是否已经下发过路由组；没有时本机无法判断某个组是否还存在。
pub(crate) fn loaded() -> bool {
    state().read().map(|value| value.loaded).unwrap_or_default()
}

/// 用模型目录接口的响应刷新快照；返回内容是否有变化。
///
/// 响应里没有 `route_groups` 字段时保持原快照不动：旧版本 Fusion 不下发这个字段，
/// 不能因此把已选中的路由组判成不可用。
pub(crate) fn replace_from_payload(payload: &Value) -> bool {
    if payload.get("route_groups").is_none() {
        return false;
    }
    let next = Snapshot {
        loaded: true,
        groups: parse_groups(payload),
    };
    let Ok(mut current) = state().write() else {
        return false;
    };
    let changed = *current != next;
    if changed {
        tracing::info!(group_count = next.groups.len(), "[RouteGroups] snapshot updated");
        *current = next;
    }
    changed
}

/// 解析目录响应里的路由组；缺字段、已关闭或 id 非法的条目直接丢弃。
pub(crate) fn parse_groups(payload: &Value) -> Vec<RouteGroupOption> {
    payload
        .get("route_groups")
        .and_then(Value::as_array)
        .map(|groups| groups.iter().filter_map(parse_group).take(MAX_GROUPS).collect())
        .unwrap_or_default()
}

fn parse_group(raw: &Value) -> Option<RouteGroupOption> {
    if raw.get("enabled").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    // 业务 ID 是雪花 int64，JSON 里是字符串；数字形式同样接受。
    let id = match raw.get("id")? {
        Value::String(id) => id.trim().parse::<i64>().ok()?,
        Value::Number(id) => id.as_i64()?,
        _ => return None,
    };
    if id <= 0 {
        return None;
    }
    let value = format!("{ROUTE_GROUP_MODEL_PREFIX}{id}");
    let name = raw
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(bounded_name)
        .unwrap_or_else(|| value.clone());
    Some(RouteGroupOption { value, name })
}

fn bounded_name(name: &str) -> String {
    if name.len() <= MAX_NAME_BYTES {
        return name.to_string();
    }
    let mut end = MAX_NAME_BYTES;
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].to_string()
}

/// 读取上游响应头里的实际模型；缺失或非法时返回 `None`。
pub(crate) fn response_model(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(RESPONSE_MODEL_HEADER)?.to_str().ok()?.trim();
    if value.is_empty() || value.len() > MAX_HEADER_VALUE_BYTES || value.chars().any(char::is_control)
    {
        return None;
    }
    Some(value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_positive_route_group_ids() {
        assert_eq!(parse_route_group_model("route-group:7"), Some(7));
        assert_eq!(parse_route_group_model("  ROUTE-GROUP:12 "), Some(12));
        assert_eq!(parse_route_group_model("route-group:0"), None);
        assert_eq!(parse_route_group_model("route-group:-3"), None);
        assert_eq!(parse_route_group_model("route-group:"), None);
        assert_eq!(parse_route_group_model("route-group:abc"), None);
        assert_eq!(parse_route_group_model("claude-opus-5-6"), None);
        assert_eq!(parse_route_group_model("my-route-group:7"), None);
    }

    #[test]
    fn keeps_enabled_groups_with_their_names() {
        let groups = parse_groups(&serde_json::json!({
            "route_groups": [
                {"id": "7", "name": "主力组", "enabled": true},
                {"id": 8, "name": "数字 ID", "enabled": true},
                {"id": "9", "name": "备用组", "enabled": false},
                {"id": "10", "name": "  ", "enabled": true},
                {"id": "0", "name": "非法", "enabled": true},
                {"name": "缺 ID", "enabled": true},
            ]
        }));
        assert_eq!(
            groups,
            vec![
                RouteGroupOption { value: "route-group:7".into(), name: "主力组".into() },
                RouteGroupOption { value: "route-group:8".into(), name: "数字 ID".into() },
                RouteGroupOption { value: "route-group:10".into(), name: "route-group:10".into() },
            ]
        );
    }

    #[test]
    fn missing_route_groups_parse_to_nothing() {
        assert!(parse_groups(&serde_json::json!({"data": []})).is_empty());
        assert!(parse_groups(&serde_json::json!({"route_groups": []})).is_empty());
    }

    #[test]
    fn rejects_unsafe_response_header_values() {
        let mut headers = HeaderMap::new();
        headers.insert(RESPONSE_MODEL_HEADER, "claude-opus-5-6".parse().unwrap());
        assert_eq!(response_model(&headers).as_deref(), Some("claude-opus-5-6"));

        let mut blank = HeaderMap::new();
        blank.insert(RESPONSE_MODEL_HEADER, "  ".parse().unwrap());
        assert_eq!(response_model(&blank), None);

        let mut control = HeaderMap::new();
        control.insert(RESPONSE_MODEL_HEADER, "a\u{7}b".parse().unwrap());
        assert_eq!(response_model(&control), None);

        assert_eq!(response_model(&HeaderMap::new()), None);
    }
}
