use crate::{
    appearance::Colors, dialog_controls::text, turn_completion::millis, workspace::Workspace,
};
use gpui_kit::{
    component::{h_flex, Icon},
    *,
};
use serde_json::Value;
use std::time::{Duration, Instant};
#[path = "composer_activity_data.rs"]
mod data;
pub(crate) use data::elapsed_label;
#[path = "composer_activity_view.rs"]
mod view;

pub(crate) struct Activity {
    owner: WeakEntity<Workspace>,
    phase: String,
    detail: String,
    active: bool,
    attention: bool,
    began: Option<Instant>,
    sample: Option<(i64, Instant)>,
    started: Option<i64>,
    tool_started: Option<i64>,
    last_tool_output: Option<i64>,
    tool: String,
    frozen: Option<Duration>,
    timer: Option<Task<()>>,
}
impl Activity {
    pub(crate) fn new(owner: WeakEntity<Workspace>) -> Self {
        Self {
            owner,
            phase: String::new(),
            detail: String::new(),
            active: false,
            attention: false,
            began: None,
            sample: None,
            started: None,
            tool_started: None,
            last_tool_output: None,
            tool: String::new(),
            frozen: None,
            timer: None,
        }
    }
    pub(crate) fn begin(&mut self, cx: &mut Context<Self>) {
        self.reset(cx);
        self.active = true;
        self.began = Some(Instant::now());
        self.phase = "正在初始化对话环境".into();
        self.detail = "正在准备会话与连接。".into();
        self.watch(cx);
        cx.notify();
    }
    pub(crate) fn submitting(&mut self, cx: &mut Context<Self>) {
        self.active = true;
        self.phase = "正在发起对话".into();
        self.detail = "正在提交本轮消息。".into();
        self.watch(cx);
        cx.notify();
    }
    pub(crate) fn reset(&mut self, cx: &mut Context<Self>) {
        self.active = false;
        self.timer = None;
        self.began = None;
        self.sample = None;
        self.started = None;
        self.tool_started = None;
        self.last_tool_output = None;
        self.frozen = None;
        self.tool.clear();
        cx.notify();
    }
    pub(crate) fn sync(&mut self, snapshot: &Value, awaiting: bool, cx: &mut Context<Self>) {
        if !matches!(
            snapshot["status"].as_str(),
            Some("connecting" | "prompting")
        ) {
            self.reset(cx);
            return;
        }
        let activity = &snapshot["activity"];
        let started = millis(&activity["started_at"]);
        if started != self.started {
            self.started = started;
            self.frozen = None;
        }
        if let Some(sample) = millis(&activity["sampled_at"]) {
            if self.sample.is_none_or(|(old, _)| old != sample) {
                self.sample = Some((sample, Instant::now()));
            }
        }
        let info = data::presentation(snapshot, awaiting);
        self.active = true;
        self.phase = info.0;
        self.detail = info.1;
        self.attention = awaiting || activity["retrying_since"].is_string();
        self.tool = info.2;
        self.tool_started = millis(&activity["tool_started_at"]);
        self.last_tool_output = ["tool_output_at", "tool_started_at", "started_at"]
            .iter()
            .filter_map(|k| millis(&activity[*k]))
            .max();
        if awaiting {
            if self.frozen.is_none() {
                self.frozen = self.elapsed();
            }
        } else {
            self.frozen = None;
        }
        self.watch(cx);
        cx.notify();
    }
    fn age(&self, at: Option<i64>) -> Option<Duration> {
        let (sample, received) = self.sample?;
        Some(Duration::from_millis(sample.saturating_sub(at?).max(0) as u64) + received.elapsed())
    }
    fn elapsed(&self) -> Option<Duration> {
        self.frozen
            .or_else(|| self.age(self.started))
            .or_else(|| self.began.map(|start| start.elapsed()))
    }
    fn watch(&mut self, cx: &mut Context<Self>) {
        if self.timer.is_some() {
            return;
        }
        self.timer = Some(cx.spawn(async move |view, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if !view
                .update(cx, |s, cx| {
                    if !s.active {
                        return false;
                    }
                    if s.owner.upgrade().is_some_and(|o| o.read(cx).visible) && s.frozen.is_none() {
                        cx.notify();
                    }
                    true
                })
                .unwrap_or(false)
            {
                break;
            }
        }));
    }
}
impl Workspace {
    pub(crate) fn sync_composer_activity(&self, data: &Value, cx: &mut Context<Self>) {
        let awaiting = self.cards.waiting();
        self.composer_activity
            .update(cx, |s, cx| s.sync(data, awaiting, cx));
    }
}
