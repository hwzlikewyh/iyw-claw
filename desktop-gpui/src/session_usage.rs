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
    revision: Option<(String, u64, u64)>,
    account: Option<String>,
    earlier: std::collections::HashMap<String, Usage>,
    pub loading: bool,
    pub error: Option<String>,
}

impl SessionUsage {
    pub(crate) fn read(page: &mut Value) -> Self {
        let stats = crate::session_details::format::history_stats(page);
        let account = page["backend_consumption"]["session"]["account_scope"]
            .as_str()
            .map(str::to_owned);
        let usage = Usage::session(page);
        Self {
            stats,
            revision: revision(page),
            account,
            last_model: page["summary"]["model"].as_str().map(str::to_owned),
            cost: usage.as_ref().map(|u| u.points(false)),
            breakdown: usage.map(|u| u.breakdown()).unwrap_or_default(),
            updated: Some(std::time::Instant::now()),
            ..Default::default()
        }
    }

    // 补读前页只有正文。保留末页未认领的账单，翻页时核对外部会话和归档版本。
    pub(crate) fn keep_earlier(&mut self, page: &mut Value) {
        if self.revision.is_some() && page["history_start"].as_u64().is_some_and(|n| n > 0) {
            self.earlier = Usage::receipts(page);
        }
    }

    pub(crate) fn attach_earlier(&self, page: &Value, history: &mut crate::transcript::History) {
        if !self.earlier.is_empty() && self.revision == revision(page) {
            history.sync_receipts(Some(&self.earlier));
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

fn revision(page: &Value) -> Option<(String, u64, u64)> {
    if !page["in_flight_user_turn_id"].is_null() {
        return None;
    }
    let external = page["summary"]["external_id"]
        .as_str()
        .filter(|s| !s.is_empty())?;
    Some((
        external.to_owned(),
        page["transcript_watermark"].as_u64()?,
        page["history_total_turns"].as_u64()?,
    ))
}

type Refresh = (
    SessionUsage,
    Option<std::collections::HashMap<String, Usage>>,
);

impl Workspace {
    fn apply_session_usage(&mut self, (mut data, receipts): Refresh) {
        let prior = &self.session_usage;
        if prior.account.is_some() && prior.account != data.account {
            return;
        }
        let idle = !self.busy
            && !self.pending
            && !self.streaming
            && self.tail.is_empty()
            && self.history.pending_row().is_none()
            && !self.history.fetching;
        if idle
            && receipts.is_some()
            && prior.revision == data.revision
            && prior.stats["confirmed_consumption"]["state"] != "confirmed"
        {
            self.history.sync_receipts(receipts.as_ref());
            if self.history.first() > 0 {
                data.earlier = receipts.unwrap_or_default();
            }
        } else {
            data.earlier = std::mem::take(&mut self.session_usage.earlier);
        }
        // 仅刷新统计不能改变已展示正文的版本。
        data.revision = self.session_usage.revision.take();
        self.session_usage.accept(data);
    }

    pub(crate) fn refresh_session_usage(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.selected.as_ref().map(|s| s.id) else {
            return;
        };
        const RECENT: std::time::Duration = std::time::Duration::from_secs(5);
        if self.session_usage.loading
            || self.history.fetching
            || self
                .session_usage
                .updated
                .is_some_and(|at| at.elapsed() < RECENT)
        {
            return;
        }
        self.session_usage.loading = true;
        self.session_usage.error = None;
        let version = (self.epoch, self.controls.epoch);
        let prior = self.session_usage.updated;
        self.run(
            cx,
            move |api| {
                let mut page = api.session_header(id, (true, true))?;
                if page["summary"]["id"] != id {
                    return Err("会话用量与当前会话不匹配".into());
                }
                let data = SessionUsage::read(&mut page);
                let receipts = (data.revision.is_some()
                    && data.stats["confirmed_consumption"]["state"] == "confirmed")
                    .then(|| Usage::receipts(&mut page));
                Ok((data, receipts))
            },
            move |s, result, cx| {
                if version != (s.epoch, s.controls.epoch)
                    || !s.active(id)
                    || s.session_usage.updated != prior
                {
                    return;
                }
                s.session_usage.loading = false;
                match result {
                    Ok(result) => s.apply_session_usage(result),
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
