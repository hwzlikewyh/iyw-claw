use super::*;
use serde_json::Value;

impl Workspace {
    pub fn load_history(&mut self, older: bool, cx: &mut Context<Self>) {
        self.read_history((older, false), cx);
    }

    fn read_history(&mut self, mode: (bool, bool), cx: &mut Context<Self>) {
        let (older, force) = mode;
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
            move |api| api.history(id, (before, force)),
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
                        this.apply_history(&data, (older, force, settled), cx);
                    }
                    Err(message) => this.status = message,
                }
            },
        );
    }

    fn apply_history(&mut self, data: &Value, mode: (bool, bool, bool), cx: &mut Context<Self>) {
        let (older, force, settled) = mode;
        if !older { self.session_usage.history(data); }
        self.history.update(data, older, cx);
        if !older
            && settled
            && !self.pending
            && !self.busy
            && !self.streaming
            && data["history_stale"] != true
            && data["in_flight_user_turn_id"].is_null()
        {
            if !self.tail.is_empty() {
                self.history.stream_ended();
            }
            self.history.clear_pending();
            self.tail.clear();
            self.history.set_live_visible(false, cx);
        }
        if !older && !force && data["history_stale"] == true {
            self.read_history((false, true), cx);
        }
        self.before = self.history.first();
        if self.status == "正在打开会话…" {
            self.status.clear();
        }
    }
}
