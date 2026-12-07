use crate::{turn_usage::Usage, workspace::Workspace};
use gpui_kit::*;
use serde_json::Value;

#[derive(Default)]
pub(crate) struct SessionUsage {
    pub stats: Value,
    pub last_model: Option<String>,
    pub live: Value,
    pub consumption: Value,
    pub loading: bool,
    pub error: Option<String>,
}

impl SessionUsage {
    pub fn history(&mut self, page: &Value) {
        self.stats = page["session_stats"].clone();
        self.last_model = page["summary"]["model"].as_str().map(str::to_owned);
        self.consumption = page["backend_consumption"]["session"].clone();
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
    pub fn usage(&self, agent: &str) -> Option<Usage> {
        let mut data = self.stats["total_usage"].clone();
        if !data.is_object() {
            return None;
        }
        if self.consumption.is_object() {
            data["confirmed_points"] = self.consumption.clone();
        } else if matches!(agent, "codex" | "claude_code") {
            data["estimated_points"] = Value::Null;
            data["confirmed_points"] = Value::Null;
        }
        serde_json::from_value(data).ok()
    }
}

impl Workspace {
    pub(crate) fn refresh_session_usage(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected.as_ref().map(|s| s.id) else {
            return;
        };
        if self.session_usage.loading {
            return;
        }
        self.session_usage.loading = true;
        self.session_usage.error = None;
        let epoch = self.epoch;
        self.run(
            cx,
            move |api| api.history(id, (None, true)),
            move |s, result, cx| {
                if s.epoch != epoch || !s.active(id) {
                    return;
                }
                s.session_usage.loading = false;
                match result {
                    Ok(data) => s.session_usage.history(&data),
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
