use crate::{turn_usage::Usage, workspace::Workspace};
use gpui_kit::*;
use serde_json::Value;

#[derive(Default)]
pub(crate) struct SessionUsage {
    pub stats: Value,
    pub last_model: Option<String>,
    pub live: Value,
    pub cost: Option<String>,
    pub breakdown: Vec<(String, String)>,
    updated: Option<std::time::Instant>,
    pub loading: bool,
    pub error: Option<String>,
}

impl SessionUsage {
    pub(crate) fn read(page: &Value) -> Self {
        let usage = Usage::session(page);
        Self {
            stats: crate::session_details::format::history_stats(page),
            last_model: page["summary"]["model"].as_str().map(str::to_owned),
            cost: usage.as_ref().and_then(Usage::points),
            breakdown: usage.map(|u| u.breakdown()).unwrap_or_default(),
            updated: Some(std::time::Instant::now()),
            ..Default::default()
        }
    }

    pub(crate) fn accept(&mut self, mut incoming: Self) {
        incoming.live = self.live.take();
        *self = incoming;
    }

    pub fn context(&self, agent: &str) -> (Option<u64>, Option<u64>) {
        if self.live.is_object() {
            let used = self.live["used"]
                .as_u64()
                .filter(|v| agent != "claude_code" || *v != 0);
            return (used, self.live["size"].as_u64().filter(|v| *v > 0));
        }
        let used = (agent != "grok")
            .then(|| self.stats["context_window_used_tokens"].as_u64())
            .flatten();
        (
            used,
            self.stats["context_window_max_tokens"]
                .as_u64()
                .filter(|v| *v > 0),
        )
    }
    pub fn percent(&self, agent: &str) -> Option<f32> {
        let (used, maximum) = self.context(agent);
        Some(used? as f32 / maximum? as f32 * 100.)
    }
}

impl Workspace {
    pub(crate) fn refresh_session_usage(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected.as_ref().map(|s| s.id) else {
            return;
        };
        const RECENT: std::time::Duration = std::time::Duration::from_secs(5);
        if self.session_usage.loading || self.history.fetching
            || self.session_usage.updated.is_some_and(|at| at.elapsed() < RECENT)
        {
            return;
        }
        self.session_usage.loading = true;
        self.session_usage.error = None;
        let version = (self.epoch, self.controls.epoch);
        let prior = self.session_usage.updated;
        self.run(
            cx,
            move |api| api.history(id, (None, true)).map(|page| SessionUsage::read(&page)),
            move |s, result, cx| {
                if version != (s.epoch, s.controls.epoch) || !s.active(id)
                    || s.session_usage.updated != prior
                {
                    return;
                }
                s.session_usage.loading = false;
                match result {
                    Ok(data) => s.session_usage.accept(data),
                    Err(error) => {
                        eprintln!("会话用量刷新失败：{error}");
                        s.session_usage.error = Some(error);
                    }
                }
                cx.notify();
            },
        );
    }
}

pub(super) fn number(value: Option<u64>) -> String {
    let Some(value) = value else {
        return "未上报".into();
    };
    let text = value.to_string();
    let mut grouped = String::new();
    for (index, ch) in text.chars().enumerate() {
        if index > 0 && (text.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    grouped
}
