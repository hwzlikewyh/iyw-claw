use crate::selector_data::{OptionItem, Selection, Setting};
use serde_json::Value;
pub(super) fn settings(limits: &Value, choice: &Selection) -> Vec<Setting> {
    let Some(maximum) = limits["context_window"].as_u64().filter(|v| *v > 0) else {
        return vec![];
    };
    let automatic = limits["default_context_window"]
        .as_u64()
        .filter(|v| *v > 0)
        .unwrap_or(maximum)
        .min(maximum);
    let mut tiers: Vec<_> = limits["context_window_tiers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .filter(|v| *v > 0 && *v <= maximum)
        .collect();
    tiers.sort_unstable();
    tiers.dedup();
    let mut context = vec![OptionItem {
        id: "auto".into(),
        name: format!("自动 · {}", tokens(automatic)),
        description: None,
    }];
    context.extend(tiers.into_iter().map(|v| OptionItem {
        id: v.to_string(),
        name: tokens(v),
        description: None,
    }));
    let mut percents: Vec<_> = limits["compaction_threshold_percents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .filter(|v| (1..=100).contains(v))
        .collect();
    percents.sort_unstable();
    percents.dedup();
    let mut compression = vec![OptionItem {
        id: "auto".into(),
        name: "自动".into(),
        description: None,
    }];
    compression.extend(percents.into_iter().map(|v| OptionItem {
        id: v.to_string(),
        name: format!("{v}%"),
        description: None,
    }));
    [
        ("context_window", "上下文窗口", context),
        ("compaction_threshold", "自动压缩阈值", compression),
    ]
    .into_iter()
    .map(|(id, label, options)| {
        let current = choice
            .values
            .get(id)
            .filter(|v| options.iter().any(|o| o.id == **v))
            .cloned()
            .unwrap_or_else(|| "auto".into());
        Setting {
            id: id.into(),
            label: label.into(),
            current,
            options,
        }
    })
    .collect()
}
pub(crate) fn tokens(value: u64) -> String {
    if value >= 1_000_000 {
        format!("{}M", value as f64 / 1_000_000.)
    } else {
        format!("{}K", value as f64 / 1_000.)
    }
}
