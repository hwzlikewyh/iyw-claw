//! 客户端模型选择器里的路由组 / 渠道选择。
//!
//! 选择属于本机用户设置：前端通过命令写入，本地网关转发 Fusion 时按当前选择
//! 注入 `x-iyw-route-group` 或 `x-iyw-channel`。二者互斥，都不选则不带头，沿用
//! 后端默认路由。选择同时落盘到用户目录，重启后继续生效。
use std::sync::{OnceLock, RwLock};

use axum::http::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};

pub(crate) const ROUTE_GROUP_HEADER: &str = "x-iyw-route-group";
pub(crate) const CHANNEL_HEADER: &str = "x-iyw-channel";
const SELECTION_FILE_NAME: &str = "route-selection.json";
const MAX_SELECTION_VALUE_BYTES: usize = 128;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSelection {
    #[serde(default)]
    pub route_group: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
}

fn normalize(value: Option<String>) -> Option<String> {
    let trimmed = value?.trim().to_string();
    if trimmed.is_empty() || trimmed.len() > MAX_SELECTION_VALUE_BYTES {
        return None;
    }
    trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':'))
        .then_some(trimmed)
}

impl RouteSelection {
    /// 路由组优先；同时传入时丢弃渠道，保证同一请求只有一个选择。
    pub fn normalized(mut self) -> Self {
        self.route_group = normalize(self.route_group);
        self.channel = normalize(self.channel);
        if self.route_group.is_some() {
            self.channel = None;
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.route_group.is_none() && self.channel.is_none()
    }

    /// 写入转发请求头；非法值（非 ASCII 标识）不注入。
    pub fn apply(&self, headers: &mut HeaderMap) {
        if let Some(value) = self.route_group.as_deref() {
            insert(headers, ROUTE_GROUP_HEADER, value);
        } else if let Some(value) = self.channel.as_deref() {
            insert(headers, CHANNEL_HEADER, value);
        }
    }
}

fn insert(headers: &mut HeaderMap, name: &'static str, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        headers.insert(HeaderName::from_static(name), value);
    }
}

fn selection_path() -> std::path::PathBuf {
    crate::paths::iyw_claw_home_dir().join(SELECTION_FILE_NAME)
}

fn load() -> RouteSelection {
    std::fs::read_to_string(selection_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<RouteSelection>(&raw).ok())
        .map(RouteSelection::normalized)
        .unwrap_or_default()
}

fn persist(selection: &RouteSelection) {
    let path = selection_path();
    if selection.is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    if let Some(parent) = path.parent() {
        if let Err(error) = std::fs::create_dir_all(parent) {
            tracing::warn!(%error, "[RouteSelection] failed to create settings directory");
            return;
        }
    }
    match serde_json::to_string_pretty(selection) {
        Ok(raw) => {
            if let Err(error) = std::fs::write(&path, raw) {
                tracing::warn!(%error, "[RouteSelection] failed to persist selection");
            }
        }
        Err(error) => tracing::warn!(%error, "[RouteSelection] failed to encode selection"),
    }
}

fn state() -> &'static RwLock<RouteSelection> {
    static STATE: OnceLock<RwLock<RouteSelection>> = OnceLock::new();
    STATE.get_or_init(|| RwLock::new(load()))
}

pub(crate) fn current() -> RouteSelection {
    state().read().map(|value| value.clone()).unwrap_or_default()
}

pub(crate) fn update(route_group: Option<String>, channel: Option<String>) -> RouteSelection {
    let next = RouteSelection { route_group, channel }.normalized();
    if let Ok(mut state) = state().write() {
        *state = next.clone();
    }
    persist(&next);
    tracing::info!(
        route_group = next.route_group.as_deref().unwrap_or_default(),
        channel = next.channel.as_deref().unwrap_or_default(),
        "[RouteSelection] updated"
    );
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(headers: &HeaderMap, name: &str) -> Option<&str> {
        headers.get(name).and_then(|value| value.to_str().ok())
    }

    #[test]
    fn route_group_injects_only_route_group_header() {
        let mut headers = HeaderMap::new();
        RouteSelection {
            route_group: Some("daily-coding".into()),
            channel: None,
        }
        .apply(&mut headers);
        assert_eq!(header(&headers, ROUTE_GROUP_HEADER), Some("daily-coding"));
        assert_eq!(header(&headers, CHANNEL_HEADER), None);
    }

    #[test]
    fn channel_injects_only_channel_header() {
        let mut headers = HeaderMap::new();
        RouteSelection {
            route_group: None,
            channel: Some("ch-a".into()),
        }
        .apply(&mut headers);
        assert_eq!(header(&headers, CHANNEL_HEADER), Some("ch-a"));
        assert_eq!(header(&headers, ROUTE_GROUP_HEADER), None);
    }

    #[test]
    fn empty_selection_leaves_headers_untouched() {
        let mut headers = HeaderMap::new();
        RouteSelection::default().apply(&mut headers);
        assert!(headers.is_empty());
    }

    #[test]
    fn route_group_wins_when_both_are_given() {
        let selection = RouteSelection {
            route_group: Some("daily".into()),
            channel: Some("ch-a".into()),
        }
        .normalized();
        assert_eq!(selection.route_group.as_deref(), Some("daily"));
        assert_eq!(selection.channel, None);
        let mut headers = HeaderMap::new();
        selection.apply(&mut headers);
        assert_eq!(header(&headers, ROUTE_GROUP_HEADER), Some("daily"));
        assert_eq!(header(&headers, CHANNEL_HEADER), None);
    }

    #[test]
    fn blank_values_normalize_to_none() {
        let selection = RouteSelection {
            route_group: Some("   ".into()),
            channel: Some("".into()),
        }
        .normalized();
        assert!(selection.is_empty());
    }

    #[test]
    fn invalid_header_values_are_rejected() {
        let selection = RouteSelection {
            route_group: None,
            channel: Some("bad\nvalue".into()),
        }
        .normalized();
        assert!(selection.is_empty());
    }

    #[test]
    fn selection_round_trips_json_as_camel_case() {
        let selection = RouteSelection::default().normalized();
        assert_eq!(
            serde_json::to_string(&selection).unwrap(),
            r#"{"routeGroup":null,"channel":null}"#
        );
        let parsed: RouteSelection =
            serde_json::from_str(r#"{"routeGroup":"daily","channel":null}"#).unwrap();
        assert_eq!(parsed.route_group.as_deref(), Some("daily"));
    }
}
