use super::*;
use serde_json::Value;
use std::time::Duration;

const ARCHIVE_RETRY_MS: [u64; 5] = [120, 300, 700, 1500, 3000];

impl Workspace {
    pub fn load_history(&mut self, older: bool, cx: &mut Context<Self>) {
        self.read_history((older, 0), cx);
    }

    fn read_history(&mut self, (older, attempt): (bool, usize), cx: &mut Context<Self>) {
        let Some(id) = self.selected.as_ref().map(|s| s.id) else {
            return;
        };
        if older {
            if self.older_pending || self.before == 0 {
                return;
            }
            self.older_pending = true;
        } else {
            self.latest_request += 1;
        }
        let epoch = self.epoch;
        let request = self.latest_request;
        let before = older.then_some(self.before);
        let settled = !self.pending && !self.busy && !self.streaming;
        self.run(
            cx,
            move |api| api.history(id, (before, attempt > 0)),
            move |this, result, cx| {
                if this.epoch != epoch
                    || !this.active(id)
                    || (!older && this.latest_request != request)
                {
                    return;
                }
                if older {
                    this.older_pending = false;
                }
                match result {
                    Ok(data) => {
                        if older && this.before != before.unwrap_or_default() {
                            return;
                        }
                        this.apply_history(&data, (older, attempt, settled), cx);
                    }
                    Err(message) => this.status = message,
                }
            },
        );
    }

    fn apply_history(
        &mut self,
        data: &Value,
        (older, attempt, settled): (bool, usize, bool),
        cx: &mut Context<Self>,
    ) {
        let idle = settled && !self.pending && !self.busy && !self.streaming;
        let stale = data["history_stale"] == true;
        if !older && stale && attempt == 0 && (!self.history.is_empty() || !self.tail.is_empty()) {
            self.read_history((false, 1), cx);
            return;
        }
        if !older && idle && self.tail.waiting_for_archive(data, cx) {
            self.retry_archive(attempt, cx);
            return;
        }
        if !older {
            self.refresh_reply_artifacts(cx);
        }
        if !older {
            self.session_usage.history(data);
        }
        self.history.update(data, older, cx);
        if !older
            && idle
            && (!stale || self.tail.has_final_text(cx))
            && data["in_flight_user_turn_id"].is_null()
        {
            if !self.tail.is_empty() {
                self.history.stream_ended();
            }
            self.history.clear_pending();
            self.tail.acknowledge_archive();
            self.history.set_live_visible(false, cx);
            self.history.tail_changed();
        }
        if !older && attempt == 0 && data["history_stale"] == true {
            self.read_history((false, 1), cx);
        }
        self.before = self.history.first();
        if self.status == "正在打开会话…" {
            self.status.clear();
        }
    }

    fn retry_archive(&self, attempt: usize, cx: &mut Context<Self>) {
        let Some(delay) = ARCHIVE_RETRY_MS.get(attempt).copied() else {
            return;
        };
        let (epoch, request) = (self.epoch, self.latest_request);
        cx.spawn(async move |owner, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(delay))
                .await;
            let _ = owner.update(cx, |s, cx| {
                if s.epoch == epoch
                    && s.latest_request == request
                    && !s.tail.is_empty()
                    && !s.pending
                    && !s.busy
                    && !s.streaming
                {
                    s.read_history((false, attempt + 1), cx);
                }
            });
        })
        .detach();
    }
}
