use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

const SCALE: u128 = 1_000_000_000_000_000_000;

#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: u64,
    pub cache_creation_input_tokens: u64,
    estimated_points: Option<f64>,
    confirmed_points: Option<Confirmed>,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Confirmed {
    account_scope: Option<String>,
    amount: Option<String>,
    records: Option<Vec<Stage>>,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Stage {
    request_id: String,
    stage_key: String,
    display_name: Option<String>,
    purpose: Option<String>,
    actual_points: Option<String>,
}

impl Stage {
    fn purpose(&self) -> &str {
        match self.purpose.as_deref() {
            Some(purpose) => purpose,
            None if self.stage_key == "tool" => "tool",
            None if self.stage_key.starts_with("vision_") => "image_analysis",
            None => "generation",
        }
    }
}

impl Usage {
    pub(crate) fn session(page: &Value) -> Option<Self> {
        let mut usage = Self::deserialize(&page["session_stats"]["total_usage"]).ok()?;
        let ledger = &page["backend_consumption"]["session"];
        usage.confirmed_points = Confirmed::deserialize(ledger).ok();
        if !ledger.is_object()
            && matches!(page["summary"]["agent_type"].as_str(), Some("codex" | "claude_code"))
        {
            usage.estimated_points = None;
        }
        Some(usage)
    }

    pub fn read(raw: &Value, page: &Value) -> Option<Self> {
        let key = raw["fork_message_id"].as_str().or(raw["id"].as_str())?;
        let confirmed = &page["backend_consumption"]["turns"][key];
        let mut usage: Self = serde_json::from_value(raw["usage"].clone())
            .ok()
            .or_else(|| serde_json::from_value(confirmed["usage"].clone()).ok())
            .or_else(|| confirmed.is_object().then(Self::default))?;
        if confirmed.is_object()
            || matches!(
                page["summary"]["agent_type"].as_str(),
                Some("codex" | "claude_code")
            )
        {
            usage.confirmed_points = serde_json::from_value(confirmed.clone()).ok();
        }
        Some(usage)
    }
    pub fn merged<'a>(values: impl Iterator<Item = &'a Self>) -> Option<Self> {
        let mut total: Option<Self> = None;
        for usage in values {
            match total.as_mut() {
                None => total = Some(usage.clone()),
                Some(sum) => {
                    sum.estimated_points = sum.estimate().zip(usage.estimate()).map(|(a, b)| a + b);
                    sum.input_tokens = sum.input_tokens.saturating_add(usage.input_tokens);
                    sum.output_tokens = sum.output_tokens.saturating_add(usage.output_tokens);
                    sum.cache_read_input_tokens = sum
                        .cache_read_input_tokens
                        .saturating_add(usage.cache_read_input_tokens);
                    sum.cache_creation_input_tokens = sum
                        .cache_creation_input_tokens
                        .saturating_add(usage.cache_creation_input_tokens);
                    if let Some(next) = &usage.confirmed_points {
                        sum.confirmed_points =
                            Some(Confirmed::merge(sum.confirmed_points.take(), next));
                    }
                }
            }
        }
        total
    }
    fn estimate(&self) -> Option<f64> {
        if [
            self.input_tokens,
            self.output_tokens,
            self.cache_read_input_tokens,
            self.cache_creation_input_tokens,
        ]
        .iter()
        .all(|n| *n == 0)
        {
            Some(0.)
        } else {
            self.estimated_points
        }
    }
    pub fn points(&self) -> Option<String> {
        if let Some(points) = self
            .confirmed_points
            .as_ref()
            .and_then(|c| c.amount.as_deref())
            .and_then(units)
        {
            return Some(fixed(points));
        }
        self.estimated_points
            .filter(|v| v.is_finite() && *v >= 0.)
            .map(|v| {
                units(&v.to_string())
                    .map(fixed)
                    .unwrap_or_else(|| format!("{v:.2}"))
            })
            .or_else(|| {
                self.confirmed_points
                    .as_ref()
                    .and_then(|c| c.records.as_ref())
                    .filter(|r| !r.is_empty())
                    .map(|_| "统计中".into())
            })
    }
    pub(super) fn generation_name(&self) -> Option<&str> {
        let stages = self.confirmed_points.as_ref()?.records.as_ref()?;
        let mut names = stages
            .iter()
            .filter(|stage| stage.purpose() == "generation")
            .filter_map(|stage| stage.display_name.as_deref().map(str::trim))
            .filter(|name| !name.is_empty());
        let first = names.next()?;
        names.all(|name| name == first).then_some(first)
    }
    pub fn breakdown(&self) -> Vec<(String, String)> {
        let mut groups = BTreeMap::new();
        let Some(stages) = self
            .confirmed_points
            .as_ref()
            .and_then(|c| c.records.as_ref())
        else {
            return Vec::new();
        };
        for record in unique(stages) {
            let purpose = match record.purpose() {
                "image_generation" => "图片生成",
                "image_editing" => "图片编辑",
                "image_analysis" => "图片分析",
                "image" => "图片消费",
                "compaction" => "上下文压缩",
                "tool" => "工具消费",
                "generation" => "模型消费",
                _ => "其它消费",
            };
            let name = record
                .display_name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map_or_else(|| purpose.into(), |s| format!("{purpose} · {s}"));
            let entry: &mut Option<u128> = groups.entry(name).or_default();
            if let Some(value) = record.actual_points.as_deref().and_then(units) {
                *entry = entry.unwrap_or(0).checked_add(value);
            }
        }
        groups
            .into_iter()
            .map(|(key, n)| (key, n.map(fixed).unwrap_or_else(|| "统计中".into())))
            .collect()
    }
}

impl Confirmed {
    fn merge(old: Option<Self>, next: &Self) -> Self {
        let Some(old) = old.filter(|v| v.account_scope == next.account_scope) else {
            return next.clone();
        };
        let mut result = next.clone();
        if old.records.is_some() || next.records.is_some() {
            let mut records = old.records.unwrap_or_default();
            records.extend(next.records.iter().flatten().cloned());
            let records: Vec<_> = unique(&records).into_iter().cloned().collect();
            result.amount = sum_decimal(records.iter().filter_map(|s| s.actual_points.as_deref()));
            result.records = Some(records);
        } else {
            result.amount = sum_decimal(old.amount.iter().chain(&next.amount).map(String::as_str));
        }
        result
    }
}
fn unique(records: &[Stage]) -> Vec<&Stage> {
    let mut stages = BTreeMap::new();
    for record in records {
        stages.insert((&record.request_id, &record.stage_key), record);
    }
    stages.into_values().collect()
}
fn sum_decimal<'a>(values: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut total = None;
    for amount in values.filter_map(units) {
        total = Some(total.unwrap_or(0u128).checked_add(amount)?);
    }
    total.map(|n| format!("{}.{:018}", n / SCALE, n % SCALE))
}
fn units(value: &str) -> Option<u128> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || fraction.len() > 18
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let units = whole.parse::<u128>().ok()?.checked_mul(SCALE)?;
    units.checked_add(if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u128>().ok()? * 10_u128.pow(18 - fraction.len() as u32)
    })
}
fn fixed(value: u128) -> String {
    let unit = SCALE / 100;
    let cents = value / unit + u128::from(value % unit >= unit / 2);
    format!("{}.{:02}", cents / 100, cents % 100)
}
