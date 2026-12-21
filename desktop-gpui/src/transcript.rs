use gpui_kit::*;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

#[path = "transcript_source.rs"]
mod source;
#[path = "transcript_view.rs"]
mod view;
#[path = "transcript_retention.rs"]
mod retention;
#[path = "transcript_recent.rs"]
mod recent;
pub(crate) use recent::Recent;
use source::{Projection, Record};
use view::Turn;

pub struct History {
    pub(crate) navigation: crate::message_nav::Navigation,
    pub(super) layout: ListState,
    records: Vec<Rc<Record>>,
    pub(super) confirmed_empty: bool,
    rows: Vec<(String, Turn)>,
    first: usize,
    retention: retention::Retention,
    receipt: Option<recent::Receipt>,
    pub(crate) fetching: bool,
    pub(crate) queued_read: Option<usize>,
    in_flight_user: Option<String>,
    showing_live: bool,
    cancelled: bool,
    pending: Option<(String, Turn)>,
    pub(crate) completions: Vec<crate::turn_completion::Completion>,
}

impl Default for History {
    fn default() -> Self {
        // 首尾两个固定位置分别承载历史分页入口和当前生成中的回复。
        let layout = ListState::new(2, ListAlignment::Top, px(800.));
        layout.set_follow_mode(FollowMode::Tail);
        Self {
            navigation: Default::default(),
            records: Vec::new(),
            confirmed_empty: false,
            rows: Vec::new(),
            first: 0,
            retention: Default::default(),
            receipt: None,
            fetching: false,
            queued_read: None,
            in_flight_user: None,
            showing_live: false,
            cancelled: false,
            pending: None,
            completions: Vec::new(),
            layout,
        }
    }
}

impl History {
    pub(crate) fn unrendered_outcome(&self) -> Option<crate::turn_completion::Outcome> {
        let completion = self.completions.last()?;
        let last = self.records.iter().rev().find(|r| r.role != "system")?;
        if last.role != "user" || !completion.contains(last.timestamp_ms?) {
            return None;
        }
        // 同一轮可追加用户输入。已有助手行承载了终态时，无需再显示尾部提示。
        (!self.records.iter().rev().any(|r| r.matches_completion(completion)))
            .then(|| completion.outcome.presentation(false))
    }
    pub(crate) fn record_completions(
        &mut self,
        incoming: Vec<crate::turn_completion::Completion>,
        cx: &mut App,
    ) {
        const MAX_COMPLETIONS: usize = 100;
        for record in incoming {
            self.completions.retain(|old| old.started != record.started);
            self.completions.push(record);
        }
        self.completions.sort_by_key(|record| record.ended);
        let excess = self.completions.len().saturating_sub(MAX_COMPLETIONS);
        self.completions.drain(..excess);
        for index in self.regroup(cx) {
            self.layout.remeasure_items(index + 1..index + 2);
        }
        self.tail_changed();
    }
    pub(super) fn last_prompt(&self, message_id: Option<&str>, started: Option<i64>) -> Option<&str> {
        let record = self.records.iter().rev().find(|record| record.role == "user")?;
        let in_turn = record.timestamp_ms.zip(started).is_some_and(|(time, start)| time >= start);
        let matches = message_id.map_or(in_turn, |id| record.key == id);
        if !record.plain_user_text || !matches {
            return None;
        }
        let turn = self.find_row(&record.key)?;
        (!turn.content.trim().is_empty()).then_some(turn.content.as_str())
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.pending.is_none()
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub(crate) fn find_row(&self, key: &str) -> Option<&Turn> {
        self.rows
            .iter()
            .find(|(id, _)| id == key)
            .map(|(_, row)| row)
    }
    pub(crate) fn matches_edit(&self, target: &crate::footer_fork::EditTarget, text: &str) -> bool {
        self.records.iter().any(|r| r.edit.as_ref() == Some(target)
            && self.find_row(&r.key).is_some_and(|row| row.copied_text() == text))
    }
    pub(crate) fn preceding_user(&self, index: usize) -> Option<usize> {
        self.rows[..index]
            .iter()
            .rposition(|(_, row)| row.role() == "user")
    }
    pub(crate) fn stream_ended(&self) {
        if let Some((_, turn)) = self
            .rows
            .last()
            .filter(|(_, turn)| turn.role() == "assistant")
        {
            turn.stream_ended();
        }
    }
    pub fn first(&self) -> usize {
        self.first
    }
    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }
    pub(super) fn row(&self, index: usize) -> (&str, &Turn) {
        let (key, row) = &self.rows[index];
        (key, row)
    }

    pub fn update(&mut self, data: &Value, older: bool, cx: &mut App) {
        if !older {
            self.confirmed_empty = data["history_stale"] != true
                && data["history_total_turns"].as_u64() == Some(0)
                && data["turns"].as_array().is_some_and(Vec::is_empty);
        }
        let old: Vec<_> = self.rows.iter().map(|(key, _)| key.clone()).collect();
        let scroll = self.layout.logical_scroll_top();
        let anchor = older
            .then(|| old.get(scroll.item_ix.saturating_sub(1)))
            .flatten()
            .cloned();
        let had_header = self.first > 0;
        let previous_first = self.first;
        let unchanged = self.merge_page(data, older) && self.first == previous_first;
        self.plan_retention(data, older);
        if unchanged && (older || (self.cancelled == (data["summary"]["status"] == "cancelled")
            && self.in_flight_user.as_deref() == data["in_flight_user_turn_id"].as_str()))
        {
            return;
        }
        if !older {
            self.cancelled = data["summary"]["status"]=="cancelled";
            self.in_flight_user = data["in_flight_user_turn_id"].as_str().map(str::to_owned);
        }
        let dirty = self.regroup(cx);
        self.sync_layout(&old);
        for index in dirty {
            self.layout.remeasure_items(index + 1..index + 2);
        }
        if had_header != (self.first > 0) {
            self.layout.remeasure_items(0..1);
        }
        if let Some(key) = anchor {
            if let Some(index) = self.rows.iter().position(|(_, turn)| turn.contains(&key)) {
                self.layout.scroll_to(ListOffset {
                    item_ix: index + 1,
                    offset_in_item: if scroll.item_ix == 0 {
                        px(0.)
                    } else {
                        scroll.offset_in_item
                    },
                });
            }
        }
    }

    fn merge_page(&mut self, data: &Value, older: bool) -> bool {
        let start = data["history_start"].as_u64().unwrap_or_default() as usize;
        let incoming = data["turns"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if older && start + incoming.len() == self.first && !self.records.is_empty() {
            let earlier: Vec<_> = incoming.iter().enumerate()
                .map(|(index, raw)| Rc::new(Record::read(raw, start + index, data)))
                .collect();
            let keys: HashSet<_> = earlier.iter().map(|r| r.key.as_str()).collect();
            // 连续向前翻页时只需索引新页，已加载的上万条记录无需再复制 ID 或引用计数。
            if keys.len() == earlier.len()
                && !self.records.iter().any(|r| keys.contains(r.key.as_str()))
            {
                self.records.splice(..0, earlier);
                self.first = start;
                return incoming.is_empty();
            }
        }
        let previous = std::mem::take(&mut self.records);
        let by_key: HashMap<_, _> = previous.iter().map(|r| (r.key.as_str(), r)).collect();
        let page = incoming.iter().enumerate().map(|(index, raw)| {
            let record = Record::read(raw, start + index, data);
            by_key
                .get(record.key.as_str())
                .filter(|old| old.as_ref() == &record)
                .map(|old| Rc::clone(old))
                .unwrap_or_else(|| Rc::new(record))
        });
        let end = start.saturating_add(incoming.len());
        let overlaps = start <= self.first + previous.len() && end >= self.first;
        if older && overlaps {
            let skip = end.saturating_sub(self.first).min(previous.len());
            self.records
                .extend(page.chain(previous[skip..].iter().cloned()));
        } else if !older && overlaps && start > self.first {
            self.records
                .extend(previous[..start - self.first].iter().cloned().chain(page));
        } else {
            self.records.extend(page);
        }
        self.first = if overlaps && !previous.is_empty() {
            self.first.min(start)
        } else {
            start
        };
        let mut seen = HashSet::new();
        self.records.retain(|record| seen.insert(record.key.clone()));
        previous.len() == self.records.len()
            && previous.iter().zip(&self.records).all(|(a, b)| Rc::ptr_eq(a, b))
    }

    pub(crate) fn set_live_visible(&mut self, visible: bool, cx: &mut App) {
        if self.showing_live == visible {
            return;
        }
        self.showing_live = visible;
        if self.in_flight_user.is_some() {
            let old = self.rows.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>();
            let dirty = self.regroup(cx);
            self.sync_layout(&old);
            for index in dirty {
                self.layout.remeasure_items(index + 1..index + 2);
            }
        }
    }
    fn sync_layout(&self, old: &[String]) {
        let keys = self.rows.iter().map(|(key, _)| key);
        let prefix = old
            .iter()
            .zip(keys.clone())
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = old[prefix..]
            .iter()
            .rev()
            .zip(keys.skip(prefix).rev())
            .take_while(|(a, b)| a == b)
            .count();
        let removed = old.len() - prefix - suffix;
        let added = self.rows.len() - prefix - suffix;
        if removed != 0 || added != 0 {
            self.layout.splice(prefix + 1..prefix + 1 + removed, added);
        }
    }
}

#[path = "transcript_groups.rs"]
mod groups;

#[path = "pending_turn.rs"]
mod pending_turn;
