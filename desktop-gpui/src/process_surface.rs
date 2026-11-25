use crate::{process_data::Step, process_fold::Fold};
use gpui_kit::component::{h_flex, text::TextView, v_flex, ActiveTheme, Icon};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::{collections::HashMap, time::Duration};

#[path = "process_controls.rs"]
mod controls;
use controls::{fold_button, row_button};

struct Row {
    data: Step,
    fold: Fold,
}

impl Row {
    fn new(data: Step) -> Self {
        Self {
            data,
            fold: Fold::new(false),
        }
    }
}

pub struct ProcessSurface {
    preferences: Option<crate::display_preferences::ConversationDisplay>,
    rows: Vec<Row>,
    archive: Fold,
    segment: Fold,
    live: bool,
    duration_ms: Option<u64>,
}

pub fn completion_label(duration_ms: Option<u64>) -> String {
    let Some(ms) = duration_ms else {
        return "已完成".into();
    };
    let seconds = Duration::from_millis(ms).as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("已完成 {hours} 小时 {minutes} 分钟 {seconds} 秒")
    } else if minutes > 0 {
        format!("已完成 {minutes} 分钟 {seconds} 秒")
    } else {
        format!("已完成 {seconds} 秒")
    }
}

impl ProcessSurface {
    pub fn new(steps: Vec<Step>, live: bool, duration_ms: Option<u64>) -> Self {
        Self {
            preferences: None,
            rows: steps.into_iter().map(Row::new).collect(),
            archive: Fold::new(live),
            segment: Fold::new(live),
            live,
            duration_ms,
        }
    }

    pub fn sync(
        &mut self,
        steps: Vec<Step>,
        live: bool,
        duration_ms: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        if self.live == live
            && self.duration_ms == duration_ms
            && self.rows.iter().map(|row| &row.data).eq(steps.iter())
        {
            return;
        }
        let mut previous: HashMap<_, _> = self
            .rows
            .drain(..)
            .map(|row| (row.data.key.clone(), row))
            .collect();
        self.rows = steps
            .into_iter()
            .map(|data| {
                if let Some(mut row) = previous.remove(&data.key) {
                    if row.data.status != "failed"
                        && data.status == "failed"
                        && self.preferences.is_some_and(|p| p.auto_open_errors)
                    {
                        row.fold = Fold::new(true);
                        self.archive = Fold::new(true);
                        self.segment = Fold::new(true);
                    }
                    row.data = data;
                    row
                } else {
                    Row::new(data)
                }
            })
            .collect();
        if self.live != live {
            self.preferences = None;
            self.archive = Fold::new(live);
            self.segment = Fold::new(live);
        }
        self.live = live;
        self.duration_ms = duration_ms;
        cx.notify();
    }

    fn toggle_row(&mut self, key: &str, cx: &mut Context<Self>) {
        if !(self.archive.open && self.segment.open) {
            return;
        }
        if let Some(row) = self.rows.iter_mut().find(|row| row.data.key == key) {
            row.fold.toggle();
            cx.notify();
        }
    }

    fn list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let immediate = cx.reduce_motion() || !window.is_visible();
        let interactive = self.archive.open && self.segment.open;
        let mut list = v_flex().gap_1();
        for (index, row) in self.rows.iter_mut().enumerate() {
            if row.data.key.starts_with("text:") {
                list = list.child(
                    TextView::markdown(("step-text", index), row.data.detail.clone())
                        .selectable(interactive),
                );
                continue;
            }
            if row.fold.sample(immediate) {
                window.request_animation_frame();
            }
            let key = row.data.key.clone();
            let header = row_button(row, index, self.live, window, cx)
                .tab_stop(interactive && !row.data.detail.is_empty())
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_row(&key, cx)));
            let mut item = v_flex().child(header);
            if row.fold.height > 0. || row.fold.open {
                let details = TextView::markdown(("tool-detail", index), row.data.detail.clone())
                    .selectable(interactive && row.fold.open);
                item = item.child(row.fold.content(
                    ("tool-fold", index),
                    v_flex().pl(px(28.)).pr_2().pb(px(7.)).child(details),
                ));
            }
            list = list.child(item);
        }
        list
    }

    fn segment_label(&self) -> String {
        let mut names = Vec::new();
        let mut count = 0;
        for row in &self.rows {
            if row.data.key.starts_with("tool:") || row.data.key.starts_with("call:") {
                count += 1;
                if names.len() < 2 && !names.contains(&row.data.title.as_str()) {
                    names.push(&row.data.title);
                }
            }
        }
        if count == 0 {
            return "执行记录".into();
        }
        let max = if names.len() > 1 { 24 } else { 52 };
        let labels = names
            .into_iter()
            .map(|s| {
                if s.chars().count() > max {
                    format!("{}…", s.chars().take(max - 1).collect::<String>())
                } else {
                    s.to_owned()
                }
            })
            .collect::<Vec<_>>();
        format!("{}　已执行 {count} 项操作", labels.join(" · "))
    }

    fn segment(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let label = if self
            .preferences
            .is_some_and(|p| p.mode == crate::display_preferences::ProcessMode::Minimal)
        {
            "执行记录".into()
        } else {
            self.segment_label()
        };
        let trigger = fold_button("process-segment", &label, cx)
            .tab_stop(self.archive.open)
            .min_h(px(32.))
            .child(
                crate::chrome::glyph(include_bytes!("../assets/sidebar/History.svg")).size(px(14.)),
            )
            .child(div().min_w_0().truncate().child(label))
            .child(self.segment.arrow(13.))
            .on_click(cx.listener(|this, _, _, cx| {
                if this.archive.open {
                    this.segment.toggle();
                    cx.notify();
                }
            }));
        let mut group = v_flex().child(h_flex().min_w_0().child(trigger));
        if self.segment.height > 0. || self.segment.open {
            let list = self.list(window, cx);
            group = group.child(self.segment.content("segment-content", list));
        }
        group
    }
}

impl Render for ProcessSurface {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let display = crate::display_preferences::Display::process(cx);
        if self.preferences != Some(display) {
            self.preferences = Some(display);
            let full = display.mode == crate::display_preferences::ProcessMode::Full;
            let failure =
                display.auto_open_errors && self.rows.iter().any(|r| r.data.status == "failed");
            self.archive =
                Fold::new(self.live || full || !display.collapse_completed_turn || failure);
            self.segment = Fold::new(self.live || full || failure);
            for row in &mut self.rows {
                row.fold = Fold::new(display.auto_open_errors && row.data.status == "failed");
            }
        }
        if self.live {
            return self.list(window, cx);
        }
        let immediate = cx.reduce_motion() || !window.is_visible();
        if self.archive.sample(immediate) | self.segment.sample(immediate) {
            window.request_animation_frame();
        }
        let label = completion_label(self.duration_ms);
        let trigger = fold_button("process-record", &label, cx)
            .child(label)
            .child(self.archive.arrow(14.))
            .on_click(cx.listener(|this, _, _, cx| {
                this.archive.toggle();
                cx.notify();
            }));
        let mut result = v_flex().child(h_flex().child(trigger));
        if self.archive.height > 0. || self.archive.open {
            let group = self.segment(window, cx);
            result = result.child(self.archive.content("archive-content", group));
        }
        result
    }
}
