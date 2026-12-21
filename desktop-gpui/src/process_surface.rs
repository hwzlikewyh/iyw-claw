use crate::{
    display_preferences::{ConversationDisplay, ProcessMode},
    process_data::Step,
    process_fold::Fold,
};
use gpui_kit::component::{h_flex, text::TextView, v_flex, ActiveTheme, Icon};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    time::Duration,
};

#[path = "process_controls.rs"]
mod controls;
#[path = "reasoning_row.rs"]
mod reasoning;
#[path = "process_rows.rs"]
mod rows;
#[path = "process_segments.rs"]
mod segments;
#[path = "archived_process.rs"]
mod archive;
pub(crate) use archive::ArchivedProcess;
pub(crate) use controls::fold_button;
use controls::row_button;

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

#[derive(Clone, Copy, PartialEq)]
pub enum Stage {
    Streaming,
    Settled,
}

pub struct ProcessSurface {
    rows: Vec<Row>,
    groups: HashMap<String, Fold>,
    preferences: Option<ConversationDisplay>,
    stage: Stage,
    moving: bool,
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
    pub(crate) fn reasoning_only(&self) -> bool {
        self.rows.iter().all(|row| row.data.thinking())
    }

    pub fn new(steps: Vec<Step>, stage: Stage) -> Self {
        Self {
            rows: steps.into_iter().map(Row::new).collect(),
            groups: HashMap::new(),
            preferences: None,
            stage,
            moving: false,
        }
    }
    pub fn sync(&mut self, steps: Vec<Step>, stage: Stage, cx: &mut Context<Self>) {
        if self.stage == stage && self.rows.iter().map(|r| &r.data).eq(&steps) {
            return;
        }
        let mut old: HashMap<_, _> = self
            .rows
            .drain(..)
            .map(|r| (r.data.key.clone(), r))
            .collect();
        self.rows = steps
            .into_iter()
            .map(|step| {
                if let Some(mut row) = old.remove(&step.key) {
                    row.data = step;
                    row
                } else {
                    Row::new(step)
                }
            })
            .collect();
        let keys: HashSet<_> = self.rows.iter().map(|r| &r.data.key).collect();
        self.groups.retain(|key, _| keys.contains(key));
        if self.stage != stage {
            self.preferences = None;
        }
        self.stage = stage;
        cx.notify();
    }

    fn settings(&mut self, cx: &App) -> ConversationDisplay {
        let display = crate::display_preferences::Display::process(cx);
        if self.preferences != Some(display) {
            if self.preferences.is_some_and(|last| {
                last.mode != display.mode || last.auto_open_errors != display.auto_open_errors
            }) {
                self.groups.clear();
            }
            self.preferences = Some(display);
        }
        display
    }

    fn segments(
        &mut self,
        display: ConversationDisplay,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut view = v_flex().w_full().min_w_0();
        for range in segments::ranges(&self.rows) {
            let empty_thinking = self.rows[range.clone()]
                .iter()
                .all(|r| r.data.thinking() && r.data.detail.trim().is_empty());
            if display.mode == ProcessMode::Full || empty_thinking {
                view = view.child(self.list(range, w, cx).pb(px(10.)));
            } else {
                let label = segments::label(&self.rows[range.clone()]);
                view = view.child(self.group(range, label, w, cx));
            }
        }
        view
    }
    fn streaming(
        &mut self,
        display: ConversationDisplay,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut body = v_flex().min_w_0().w_full().gap_1();
        let first_tool = self
            .rows
            .iter()
            .position(|r| !r.data.text() && !r.data.thinking())
            .unwrap_or(self.rows.len());
        body = body.child(self.list(0..first_tool, w, cx));
        let cutoff = if display.mode == ProcessMode::Full {
            0
        } else {
            segments::history_cutoff(self.rows.len() - first_tool)
        };
        for offset in (0..cutoff).step_by(segments::BATCH) {
            let start = first_tool + offset;
            let end = start + segments::BATCH;
            let summary = segments::summary(&self.rows[start..end]);
            let label = format!("{summary} · {}–{}", offset + 1, offset + segments::BATCH);
            body = body.child(self.group(start..end, label, w, cx));
        }
        body.child(self.list(first_tool + cutoff..self.rows.len(), w, cx))
    }
}
impl Render for ProcessSurface {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let display = self.settings(cx);
        self.moving = false;
        let content = match self.stage {
            Stage::Streaming => self.streaming(display, w, cx),
            Stage::Settled => self.segments(display, w, cx),
        };
        if self.moving { w.request_animation_frame(); }
        content
    }
}
