use super::*;
use std::time::{Duration, Instant};

const AGENT_INPUT_WINDOW: Duration = Duration::from_millis(250);
const ACTIVITY_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Activity {
    last: Option<Instant>,
    agent: Option<(String, Instant)>,
}

impl Browser {
    pub(super) fn ignore_agent_input(&mut self, tab: &str) {
        self.activity.agent = Some((tab.to_owned(), Instant::now()));
    }

    pub(super) fn webview_event(
        &mut self,
        (tab, find): (&str, bool),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.visible || self.state.full || self.state.active.as_deref() != Some(tab) {
            return;
        }
        if find {
            if let Some(field) = &self.find {
                field.update(cx, |f, cx| {
                    f.focus(w, cx);
                    f.select_all(w, cx);
                });
            } else {
                self.toggle_find(w, cx);
            }
            return;
        }
        if !self.state.page_tools
            || self
                .activity
                .last
                .is_some_and(|t| t.elapsed() < ACTIVITY_INTERVAL)
        {
            return;
        }
        if self
            .activity
            .agent
            .as_ref()
            .is_some_and(|(id, at)| id == tab && at.elapsed() < AGENT_INPUT_WINDOW)
        {
            return;
        }
        self.activity.last = Some(Instant::now());
        self.send(json!({"action":"activity","tab":tab}));
    }
}

pub(super) fn observe<'a>(
    builder: wry::WebViewBuilder<'a>,
    tab: String,
    events: super::transfer::Relay,
) -> wry::WebViewBuilder<'a> {
    // 只接收原生页面脚本的两个通知，不向网页提供工作台命令或服务身份。
    builder
        .with_initialization_script_for_main_only(
            include_str!("../../src-tauri/src/browser/native/page.js"),
            true,
        )
        .with_ipc_handler(move |message| {
            let find = match message.body().as_str() {
                r#"{"type":"find"}"# => true,
                r#"{"type":"input"}"# => false,
                _ => return,
            };
            let _ = events.try_send(Notice::Activity(tab.clone(), find));
        })
}
