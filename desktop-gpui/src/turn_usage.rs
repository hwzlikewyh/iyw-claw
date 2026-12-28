use serde::Deserialize;
use serde_json::Value;
use std::sync::Arc;

#[path = "turn_points.rs"]
mod points;
use points::{label, units};

const SCALE: u128 = 1_000_000_000_000_000_000;

#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: u64,
    pub cache_creation_input_tokens: u64,
    estimated_points: Option<f64>,
    #[serde(skip)]
    confirmed_points: Option<Arc<Confirmed>>,
}
#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
struct Confirmed {
    state: State,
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

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum State {
    Confirmed,
    Partial,
    Pending,
    #[default]
    #[serde(other)]
    Unavailable,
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
    pub(crate) fn session(page: &mut Value) -> Option<Self> {
        let ledger = page
            .get_mut("backend_consumption")
            .and_then(|v| v.get_mut("session"))
            .map(Value::take)
            .unwrap_or_default();
        let mut usage = Self::deserialize(&page["session_stats"]["total_usage"])
            .ok()
            .or_else(|| ledger.is_object().then(Self::default))?;
        usage.confirmed_points = Some(Arc::new(Confirmed::deserialize(ledger).unwrap_or_default()));
        Some(usage)
    }

    pub fn read(raw: &Value, page: &mut Value) -> Option<Self> {
        let key = raw["fork_message_id"].as_str().or(raw["id"].as_str())?;
        let ledger_only = matches!(
            page["summary"]["agent_type"].as_str(),
            Some("codex" | "claude_code")
        );
        let verified = page["backend_consumption"].is_object();
        let receipt = (raw["role"] == "assistant")
            .then(|| {
                page.get_mut("backend_consumption")?
                    .get_mut("turns")?
                    .as_object_mut()?
                    .remove(key)
            })
            .flatten()
            .filter(Value::is_object);
        let mut usage = Self::deserialize(&raw["usage"])
            .ok()
            .or_else(|| Self::deserialize(&receipt.as_ref()?["usage"]).ok())
            .or_else(|| receipt.is_some().then(Self::default))?;
        let confirmed = match receipt {
            Some(value) => Confirmed::deserialize(value).ok(),
            None if ledger_only => (!verified).then(Confirmed::default),
            None => Confirmed::deserialize(&raw["usage"]["confirmed_points"]).ok(),
        };
        usage.confirmed_points = confirmed.map(Arc::new);
        Some(usage)
    }
    pub fn merged(values: impl Iterator<Item = Self>) -> Option<Self> {
        let mut total: Option<Self> = None;
        for usage in values {
            match total.as_mut() {
                None => total = Some(usage),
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
                        match &mut sum.confirmed_points {
                            Some(old) => Arc::make_mut(old).merge(next),
                            None => sum.confirmed_points = Some(next.clone()),
                        }
                    }
                }
            }
        }
        total
    }
    pub(crate) fn receipts(page: &mut Value) -> std::collections::HashMap<String, Self> {
        let turns = page
            .get_mut("backend_consumption")
            .and_then(|v| v.get_mut("turns"));
        let Some(Value::Object(records)) = turns.map(Value::take) else {
            return Default::default();
        };
        records
            .into_iter()
            .filter_map(|(id, data)| {
                let mut usage = Self::deserialize(&data["usage"]).unwrap_or_default();
                usage.confirmed_points = Some(Arc::new(Confirmed::deserialize(data).ok()?));
                Some((id, usage))
            })
            .collect()
    }

    pub(crate) fn apply_receipt(slot: &mut Option<Self>, receipt: Option<Self>) -> bool {
        let Some(current) = slot.as_mut() else {
            *slot = receipt;
            return slot.is_some();
        };
        let points = receipt.and_then(|u| u.confirmed_points);
        let cleared_estimate = points.is_none() && current.estimated_points.take().is_some();
        if current.confirmed_points == points {
            return cleared_estimate;
        }
        current.confirmed_points = points;
        true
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
    pub fn points(&self, pad: bool) -> String {
        let ledger = self.confirmed_points.as_deref();
        let amount = ledger.and_then(|c| c.amount.as_deref()).and_then(units);
        let value = amount.or_else(|| {
            self.estimated_points
                .filter(|v| v.is_finite() && *v >= 0.0)
                .and_then(|v| units(&v.to_string()).or_else(|| (v > 0.0 && v < 0.01).then_some(1)))
        });
        label(value, ledger.map(|c| c.state), pad)
    }

    pub(crate) fn points_hint(&self) -> &'static str {
        let key = match self.confirmed_points.as_deref().map(|c| c.state) {
            Some(State::Confirmed) => "confirmedHint",
            Some(State::Partial) => "partialHint",
            Some(State::Pending) => "pendingHint",
            _ if self.estimated_points.is_some() => "estimateHint",
            _ => "unavailableHint",
        };
        points::message(key)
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
        let Some(stages) = self
            .confirmed_points
            .as_ref()
            .and_then(|c| c.records.as_deref())
        else {
            return Vec::new();
        };
        points::grouped(stages)
    }
}
