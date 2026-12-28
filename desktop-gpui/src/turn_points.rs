use super::{Confirmed, Stage, State, SCALE};
use std::collections::HashMap;

pub(super) fn message(key: &str) -> &'static str {
    crate::native_language::active_catalog()["UsagePoints"][key]
        .as_str()
        .unwrap_or_default()
}

pub(super) fn label(value: Option<u128>, state: Option<State>, pad: bool) -> String {
    let pending = message("pending");
    let Some(amount) = value else {
        return pending.into();
    };
    if state == Some(State::Pending)
        || (amount == 0 && state.is_some_and(|s| s != State::Confirmed))
    {
        return pending.into();
    }
    let text = message("value").replace("{points}", &fixed(amount, pad));
    if state == Some(State::Partial) {
        format!("{text}  {pending}")
    } else {
        text
    }
}

impl Confirmed {
    pub(super) fn merge(&mut self, next: &Self) {
        if self.account_scope != next.account_scope {
            self.clone_from(next);
            if self.amount.is_some() {
                self.state = State::Partial;
            }
            return;
        }
        let mut complete = self.state == State::Confirmed && next.state == State::Confirmed;
        let pending = self.state == State::Pending || next.state == State::Pending;
        let total = if self.records.is_some() || next.records.is_some() {
            complete &= self.records.is_some() && next.records.is_some();
            let mut records = self.records.take().unwrap_or_default();
            records.extend(next.records.iter().flatten().cloned());
            let keep = unique_indices(&records);
            let mut index = 0;
            records.retain(|_| {
                let kept = keep[index];
                index += 1;
                kept
            });
            let sum = sum(
                records.iter().map(|s| s.actual_points.as_deref()),
                &mut complete,
            );
            self.records = Some(records);
            sum
        } else {
            sum(
                [self.amount.as_deref(), next.amount.as_deref()].into_iter(),
                &mut complete,
            )
        };
        self.amount = total.map(|n| format!("{}.{:018}", n / SCALE, n % SCALE));
        self.state = match total {
            Some(_) if complete => State::Confirmed,
            Some(_) => State::Partial,
            None if pending => State::Pending,
            None => State::Unavailable,
        };
    }
}

fn sum<'a>(values: impl Iterator<Item = Option<&'a str>>, complete: &mut bool) -> Option<u128> {
    let mut total = None;
    for amount in values {
        if let Some(value) = amount.and_then(units) {
            total = Some(total.unwrap_or(0u128).checked_add(value)?);
        } else {
            *complete = false;
        }
    }
    total
}

fn unique_indices(records: &[Stage]) -> Vec<bool> {
    let mut seen = HashMap::<_, usize>::new();
    let mut keep = vec![false; records.len()];
    for (index, record) in records.iter().enumerate() {
        let key = (&record.request_id, &record.stage_key);
        if let Some(&old) = seen.get(&key) {
            if record.actual_points.is_none() && records[old].actual_points.is_some() {
                continue;
            }
            keep[old] = false;
        }
        seen.insert(key, index);
        keep[index] = true;
    }
    keep
}

pub(super) fn grouped(stages: &[Stage]) -> Vec<(String, String)> {
    let mut groups = Vec::<(String, Option<u128>, bool)>::new();
    let mut slots = HashMap::new();
    for (record, keep) in stages.iter().zip(unique_indices(stages)) {
        if !keep {
            continue;
        }
        let name = record.display_name.as_deref().unwrap_or_default().trim();
        let key = (record.purpose(), name);
        let slot = *slots.entry(key).or_insert_with(|| {
            let purpose = purpose_label(key.0);
            let title = if name.is_empty() {
                purpose.into()
            } else {
                format!("{purpose} · {name}")
            };
            groups.push((title, None, false));
            groups.len() - 1
        });
        let (_, total, pending) = &mut groups[slot];
        match record.actual_points.as_deref().and_then(units) {
            Some(value) => *total = total.unwrap_or(0).checked_add(value),
            None => *pending = true,
        }
    }
    groups
        .into_iter()
        .map(|(title, amount, pending)| {
            (
                title,
                label(amount, pending.then_some(State::Partial), false),
            )
        })
        .collect()
}

fn purpose_label(purpose: &str) -> &'static str {
    message(match purpose {
        "image_generation" => "imageGenerationUsage",
        "image_editing" => "imageEditingUsage",
        "image_analysis" => "imageAnalysisUsage",
        "image" => "imageUsage",
        "compaction" => "compactionUsage",
        "tool" => "toolUsage",
        "generation" => "modelUsage",
        _ => "otherUsage",
    })
}

pub(super) fn units(value: &str) -> Option<u128> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if value.ends_with('.')
        || whole.is_empty()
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
fn fixed(value: u128, pad: bool) -> String {
    let unit = SCALE / 100;
    let cents = value / unit + u128::from(value % unit >= unit / 2);
    if value > 0 && value < unit {
        return "<0.01".into();
    }
    let whole = u64::try_from(cents / 100)
        .map(|v| crate::session_usage::number(Some(v)))
        .unwrap_or_else(|_| (cents / 100).to_string());
    let text = format!("{whole}.{:02}", cents % 100);
    if pad {
        text
    } else {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}
