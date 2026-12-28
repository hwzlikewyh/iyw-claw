use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Choice {
    #[serde(rename = "routeGroup", alias = "route_group")]
    pub group: Option<String>,
    pub channel: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Health {
    Off,
    Bad,
    Warn,
    Ok,
}

impl Health {
    fn parse(status: &str) -> Self {
        match status.to_ascii_lowercase().as_str() {
            "ok" | "healthy" => Self::Ok,
            "warn" | "warning" | "slow" => Self::Warn,
            "bad" | "down" | "unhealthy" => Self::Bad,
            _ => Self::Off,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Ok => "健康",
            Self::Warn => "延迟偏高",
            Self::Bad => "不可用",
            Self::Off => "已下线",
        }
    }
}

pub(super) struct Channel {
    pub id: String,
    pub name: String,
    pub status: Health,
    pub latency: Option<f64>,
    pub multiplier: Option<f64>,
}

pub(super) struct Options {
    pub default_multiplier: Option<f64>,
    pub health: Health,
    pub channels: Vec<Channel>,
}

pub(crate) struct Group {
    pub id: String,
    pub name: String,
    pub note: Option<String>,
    pub routing: String,
    pub rule_count: usize,
    pub affinity: Option<String>,
    pub models: Vec<String>,
    pub(super) health: Health,
    pub range: Option<(f64, f64)>,
}

#[derive(Default)]
pub(crate) struct Catalog {
    pub(super) groups: Vec<Arc<Group>>,
    pub(super) models: HashMap<String, Options>,
}

fn payload(raw: &Value) -> &Value {
    raw.get("data").filter(|v| !v.is_null()).unwrap_or(raw)
}

fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn field<'a>(value: &'a Value, keys: &[&str]) -> &'a Value {
    keys.iter().filter_map(|key| value.get(key)).find(|v| !v.is_null()).unwrap_or(&Value::Null)
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|v| !v.is_empty())
}

fn id(value: &Value) -> Option<String> {
    if value.is_number() {
        return Some(value.to_string());
    }
    text(value).map(str::to_owned)
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| text(value)?.parse().ok()).filter(|v| v.is_finite())
}

pub(super) fn multiplier(value: f64) -> String {
    format!("{value:.6}x")
}

fn parse_channel(raw: &Value) -> Option<Channel> {
    let id = id(field(raw, &["id", "channel_id", "channelId"]))?;
    let name = text(&raw["name"]).or_else(|| text(&raw["channel_name"])).unwrap_or(&id).to_owned();
    Some(Channel {
        id,
        name,
        status: Health::parse(text(field(raw, &["status", "health"])).unwrap_or_default()),
        latency: number(field(raw, &["latency_ms", "latencyMs", "latency"])),
        multiplier: number(field(raw, &["multiplier", "mult"])),
    })
}

fn member(row: &Value) -> Option<(&str, String)> {
    if row["off"] == true || row["invalid"] == true {
        return None;
    }
    let channel = id(field(row, &["channel", "channel_id", "channelId"]))?;
    Some((text(&row["model"])?, channel))
}

fn parse_group(raw: &Value, channels: &HashMap<&str, &Channel>) -> Option<Arc<Group>> {
    if raw["enabled"] == false { return None; }
    let id = id(field(raw, &["id", "group_id", "groupId"]))?;
    let routing = text(&raw["routing"]).unwrap_or("fast");
    let name = text(&raw["name"]).unwrap_or(&id).to_owned();
    let mut models = Vec::new();
    let mut seen = HashSet::new();
    let mut health = Health::Off;
    let mut range: Option<(f64, f64)> = None;
    for (model, channel) in rows(&raw["members"]).filter_map(member) {
        if seen.insert(model) { models.push(model.to_owned()); }
        let Some(ch) = channels.get(channel.as_str()) else { continue };
        health = health.max(ch.status).max(Health::Bad);
        if let Some(n) = ch.multiplier.filter(|n| *n >= 0.) {
            let (low, high) = range.unwrap_or((n, n));
            range = Some((low.min(n), high.max(n)));
        }
    }
    Some(Arc::new(Group {
        id,
        name,
        note: text(field(raw, &["note", "description"])).map(str::to_owned),
        models,
        rule_count: rows(&raw["rules"]).count(),
        affinity: text(&raw["affinity"]).map(affinity_label),
        routing: match routing.to_ascii_lowercase().as_str() {
            "fast" | "smart" => "自动择优（谁快用谁）",
            "order" => "按顺序（主备）",
            "weight" => "按权重分配",
            "rotate" => "轮询",
            "usage" => "用量均衡",
            _ => routing,
        }
        .to_owned(),
        health,
        range,
    }))
}

fn affinity_label(value: &str) -> String {
    match value.to_ascii_lowercase().as_str() {
        "session" => "会话粘性",
        "turn" => "按轮次",
        "off" => "关闭",
        _ => value,
    }.to_owned()
}

impl Catalog {
    pub(crate) fn parse(raw: &Value) -> Self {
        let (groups, options) = (&raw["route_groups"], &raw["channel_options"]);
        if !groups.is_array() || !options.is_object() { return Self::default(); }
        let mut entries = Vec::new();
        for row in rows(&payload(options)["models"]) {
            let Some(model) = text(field(row, &["model", "id"])) else { continue };
            let channels: Vec<_> = rows(&row["channels"]).filter_map(parse_channel).collect();
            let default_multiplier =
                number(field(row, &["default_multiplier", "defaultMultiplier", "price_multiplier"]));
            let health = channels.iter().map(|ch| ch.status).max()
                .map(|status| status.max(Health::Bad)).unwrap_or(Health::Off);
            entries.push((model.to_owned(), Options { channels, default_multiplier, health }));
        }
        // 与网关目录顺序一致，同一渠道取最后一条。摘要只在目录刷新时计算。
        let by_id = entries.iter().flat_map(|(_, entry)| &entry.channels)
            .map(|ch| (ch.id.as_str(), ch)).collect();
        let groups = rows(groups).filter_map(|row| parse_group(row, &by_id)).collect();
        let models = entries.into_iter().rev().collect();
        Self { groups, models }
    }

    pub(super) fn group(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id).map(AsRef::as_ref)
    }
}
