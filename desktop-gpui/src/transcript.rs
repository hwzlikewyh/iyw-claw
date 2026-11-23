use crate::{process_data::Step, process_surface::ProcessSurface};
use gpui_kit::component::{
    text::{TextView, TextViewState},
    v_flex,
};
use gpui_kit::*;
use serde_json::Value;
use std::collections::HashMap;

pub(super) struct Turn {
    role: String,
    duration_ms: Option<u64>,
    content: String,
    revision: u64,
    process: Option<Entity<ProcessSurface>>,
}

impl Turn {
    fn read(raw: &Value, prior: Option<Self>, cx: &mut App) -> Self {
        let role = raw["role"].as_str().unwrap_or("assistant").to_owned();
        let blocks = raw["blocks"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let steps = if role == "assistant" {
            Step::historical(blocks)
        } else {
            Vec::new()
        };
        let content = blocks
            .iter()
            .filter_map(|block| match block["type"].as_str() {
                Some("text") => block["text"].as_str(),
                Some("image" | "image_generation") => Some("〔图片〕"),
                Some("thinking") if role != "assistant" => block["text"].as_str(),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let mut previous = prior.unwrap_or_else(|| Self {
            role: role.clone(),
            duration_ms: None,
            content: String::new(),
            process: None,
            revision: 0,
        });
        if previous.content != content {
            previous.revision += 1;
            previous.content = content;
        }
        previous.role = role;
        previous.duration_ms = raw["duration_ms"].as_u64();
        sync_process(
            &mut previous.process,
            steps,
            false,
            previous.duration_ms,
            cx,
        );
        previous
    }

    pub(super) fn render(&self, key: String, w: &mut Window, cx: &mut App) -> Div {
        let name = match self.role.as_str() {
            "user" => "你",
            "system" => "系统",
            _ => "原助理",
        };
        let mut turn = v_flex()
            .min_w_0()
            .gap_2()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(name));
        if let Some(process) = &self.process {
            turn = turn.child(process.clone());
        } else if self.role == "assistant" {
            turn = turn.child(
                div()
                    .text_xs()
                    .child(crate::process_surface::completion_label(self.duration_ms)),
            );
        }
        if !self.content.is_empty() {
            let id = SharedString::from(format!("message:{key}:{}", self.revision));
            let body =
                w.use_keyed_state(id, cx, |_, cx| TextViewState::markdown(&self.content, cx));
            turn = turn.child(TextView::new(&body).selectable(true));
        }
        turn
    }
}

pub struct History {
    pub(super) layout: ListState,
    rows: Vec<(String, Turn)>,
    first: usize,
    pending: Option<(String, Turn)>,
}

impl Default for History {
    fn default() -> Self {
        // 首尾两个固定位置分别承载历史分页入口和当前生成中的回复。
        let layout = ListState::new(2, ListAlignment::Top, px(800.));
        layout.set_follow_mode(FollowMode::Tail);
        Self {
            rows: Vec::new(),
            first: 0,
            pending: None,
            layout,
        }
    }
}
impl History {
    pub(super) fn last_prompt(&self) -> Option<&str> {
        self.rows
            .iter()
            .rev()
            .find(|(_, t)| t.role == "user" && !t.content.trim().is_empty())
            .map(|(_, t)| t.content.as_str())
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.pending.is_none()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn update(&mut self, data: &Value, older: bool, cx: &mut App) {
        let first = data["history_start"].as_u64().unwrap_or_default() as usize;
        let incoming = data["turns"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let keys: Vec<_> = incoming
            .iter()
            .enumerate()
            .map(|(index, raw)| {
                raw["id"]
                    .as_str()
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("history:{}", first + index))
            })
            .collect();
        let old: Vec<String> = self.rows.iter().map(|(key, _)| key.clone()).collect();
        let header_anchor =
            older && !old.is_empty() && self.layout.logical_scroll_top().item_ix == 0;
        let mut order = old.clone();
        if older {
            order.splice(0..0, keys.iter().cloned());
        } else {
            order.truncate(first.saturating_sub(self.first).min(order.len()));
            order.extend(keys.iter().cloned());
        }
        let mut by_id: HashMap<_, _> = self.rows.drain(..).collect();
        for (key, raw) in keys.into_iter().zip(incoming) {
            let turn = Turn::read(raw, by_id.remove(&key), cx);
            by_id.insert(key, turn);
        }
        self.rows = order
            .into_iter()
            .filter_map(|key| by_id.remove(&key).map(|turn| (key, turn)))
            .collect();
        let previous_first = self.first;
        self.first = if older || self.rows.len() == incoming.len() {
            first
        } else {
            self.first.min(first)
        };
        self.sync_layout(&old);
        let begin = first.saturating_sub(self.first).min(self.rows.len());
        let end = (begin + incoming.len()).min(self.rows.len());
        self.layout.remeasure_items(begin + 1..end + 1);
        if (previous_first == 0) != (self.first == 0) {
            self.layout.remeasure_items(0..1);
        }
        if header_anchor {
            if let Some(index) = self.rows.iter().position(|(key, _)| key == &old[0]) {
                self.layout.scroll_to(ListOffset {
                    item_ix: index + 1,
                    offset_in_item: px(0.),
                });
            }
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

pub fn sync_process(
    view: &mut Option<Entity<ProcessSurface>>,
    steps: Vec<Step>,
    live: bool,
    duration_ms: Option<u64>,
    cx: &mut App,
) {
    if steps.is_empty() {
        *view = None;
        return;
    }
    if let Some(view) = view {
        view.update(cx, |surface, cx| surface.sync(steps, live, duration_ms, cx));
    } else {
        *view = Some(cx.new(|_| ProcessSurface::new(steps, live, duration_ms)));
    }
}

pub fn live(value: &Value) -> String {
    value["live_message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|part| part["kind"] == "text")
        .filter_map(|part| part["text"].as_str())
        .collect::<String>()
}

#[path = "pending_turn.rs"]
mod pending_turn;
