//! 客户端模型选择器里的渠道选择。
//!
//! 路由组现在就是一个模型名（`route-group:<id>`，见 `route_groups`），随模型选择
//! 一起生效，本地网关不再注入路由组请求头。选择属于本机用户设置：前端通过命令
//! 写入，本地网关转发 Fusion 时按当前选择注入 `x-iyw-channel`；不选则不带头，
//! 沿用后端默认路由。选择同时落盘到用户目录，重启后继续生效。
use std::sync::{OnceLock, RwLock};

use axum::http::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};

pub(crate) const CHANNEL_HEADER: &str = "x-iyw-channel";
/// 调用方自带的路由组请求头一律剥离：路由组只能通过模型名生效。
pub(crate) const ROUTE_GROUP_HEADER: &str = "x-iyw-route-group";
const SELECTION_FILE_NAME: &str = "route-selection.json";
const MAX_SELECTION_VALUE_BYTES: usize = 128;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteSelection {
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
    pub fn normalized(mut self) -> Self {
        self.channel = normalize(self.channel);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.channel.is_none()
    }

    /// 写入转发请求头；非法值（非 ASCII 标识）不注入。
    pub fn apply(&self, headers: &mut HeaderMap) {
        if let Some(value) = self.channel.as_deref() {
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

pub(crate) fn update(channel: Option<String>) -> RouteSelection {
    let next = RouteSelection { channel }.normalized();
    if let Ok(mut state) = state().write() {
        *state = next.clone();
    }
    persist(&next);
    tracing::info!(
        channel = next.channel.as_deref().unwrap_or_default(),
        "[RouteSelection] updated"
    );
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
        headers.get(name).and_then(|value| value.to_str().ok())
    }

    #[test]
    fn channel_injects_only_channel_header() {
        let mut headers = HeaderMap::new();
        RouteSelection {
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
    fn blank_values_normalize_to_none() {
        let selection = RouteSelection {
            channel: Some("   ".into()),
        }
        .normalized();
        assert!(selection.is_empty());
    }

    #[test]
    fn invalid_header_values_are_rejected() {
        let selection = RouteSelection {
            channel: Some("bad\nvalue".into()),
        }
        .normalized();
        assert!(selection.is_empty());
    }

    #[test]
    fn selection_round_trips_json_as_camel_case() {
        let selection = RouteSelection::default().normalized();
        assert_eq!(serde_json::to_string(&selection).unwrap(), r#"{"channel":null}"#);
        let parsed: RouteSelection = serde_json::from_str(r#"{"channel":"ch-a"}"#).unwrap();
        assert_eq!(parsed.channel.as_deref(), Some("ch-a"));
    }

    #[test]
    fn legacy_route_group_field_is_dropped() {
        // 旧版本落盘的选择带路由组；路由组改走模型名后必须整体丢弃，不能继续注入请求头。
        let parsed: RouteSelection =
            serde_json::from_str(r#"{"routeGroup":"7","channel":"ch-a"}"#).unwrap();
        assert_eq!(parsed.channel.as_deref(), Some("ch-a"));
        let mut headers = HeaderMap::new();
        parsed.apply(&mut headers);
        assert_eq!(header(&headers, ROUTE_GROUP_HEADER), None);
    }
}
