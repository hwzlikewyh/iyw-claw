use crate::{turn_completion::millis, workspace::Workspace};
use gpui_kit::*;
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Retry {
    pub expanded: bool,
    pub active: bool,
    pub attempt: Option<u64>,
    pub max: Option<u64>,
    pub reason: String,
    pub diagnose: bool,
    deadline: Option<Instant>,
    sample: String,
    pub timer: Option<Task<()>>,
}

pub(crate) fn empty_stream_message() -> &'static str {
    crate::native_language::active_catalog()["Folder"]["chat"]["acpConnections"]["modelNetwork"]
        ["emptyStreamTimeout"].as_str().unwrap_or("等待模型回复超时，已完成的步骤会保留。")
}

impl Retry {
    pub fn sync(&mut self, data: &Value) {
        let activity = &data["activity"];
        self.active = data["status"] == "prompting" && activity["retrying_since"].is_string();
        if !self.active {
            *self = Self::default();
            return;
        }
        self.attempt = activity["retry_attempt"].as_u64();
        self.max = activity["retry_max_attempts"].as_u64();
        let reason = activity["retry_reason"].as_str().unwrap_or("");
        let error = crate::request_error::RequestError::read(reason);
        self.reason = match crate::fusion_error::text(reason) {
            _ if reason == "emptyStreamTimeout" => empty_stream_message().into(),
            Some("points_balance_unavailable") => {
                "正在自动重新查询点数余额，无需重复发送消息。".to_owned()
            }
            Some(_) => error.title.to_owned(),
            None => error.detail,
        };
        self.diagnose = reason != "emptyStreamTimeout" && (matches!(
            reason,
            "" | "networkError" | "serverError" | "streamDisconnected"
        ) || error.diagnose);
        let sample = format!("{}:{}", activity["sampled_at"], activity["retry_at"]);
        if sample != self.sample {
            self.sample = sample;
            self.deadline = millis(&activity["retry_at"])
                .zip(millis(&activity["sampled_at"]))
                .and_then(|(next, now)| {
                    Instant::now()
                        .checked_add(Duration::from_millis(next.saturating_sub(now).max(0) as u64))
                });
        }
    }

    pub fn label(&self) -> String {
        let progress = match (self.attempt, self.max) {
            (Some(attempt), Some(max)) => format!("正在重试 {attempt}/{max}"),
            (Some(attempt), None) => format!("正在重试，第 {attempt} 次"),
            _ => "正在重试".into(),
        };
        match self.deadline {
            Some(deadline) if deadline > Instant::now() => {
                let seconds = deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis()
                    .div_ceil(1000);
                format!("{progress} · {seconds} 秒后重试")
            }
            Some(_) => format!("{progress} · 正在重新连接"),
            None => progress,
        }
    }
}

impl Workspace {
    pub(crate) fn watch_retry(&mut self, cx: &mut Context<Self>) {
        if !self.failure.retry.active || self.failure.retry.timer.is_some() {
            return;
        }
        let epoch = self.epoch;
        self.failure.retry.timer = Some(cx.spawn(async move |view, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let active = view
                .update(cx, |s, cx| {
                    if s.epoch != epoch || !s.failure.retry.active {
                        return false;
                    }
                    if s.visible {
                        cx.notify();
                    }
                    true
                })
                .unwrap_or(false);
            if !active {
                break;
            }
        }));
    }
}
