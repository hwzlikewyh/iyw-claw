use super::*;

impl Workspace {
    pub(super) fn apply_snapshot(&mut self, result: Result<Option<&Value>, String>, cx: &mut Context<Self>) -> bool {
        let data = match result {
            Ok(Some(data)) => data,
            other => return self.clear_snapshot(other, cx),
        };
        // 提交准备阶段仍可能收到上一轮的新事件，不能提前把当前轮判为完成。
        if (self.streaming || self.busy)
            && data["status"] == "connected"
            && self.failure.awaits_turn(data)
            && data["last_error"].is_null()
        {
            return true;
        }
        if self
            .snapshot_after
            .is_some_and(|seq| data["event_seq"].as_u64().is_some_and(|next| next <= seq))
        {
            return true;
        }
        self.snapshot_after = None;
        self.render_snapshot(data, cx)
    }

    fn clear_snapshot(&mut self, result: Result<Option<&Value>, String>, cx: &mut Context<Self>) -> bool {
        if let Some(chat) = &self.selected {
            self.tasks.forget(chat.id);
        }
        self.side.sync(&Value::Null, cx);
        self.connection = None;
        self.tasks.background = 0;
        self.delivery.reset();
        self.streaming = false;
        self.busy = false;
        self.composer_activity.update(cx, |state, cx| state.reset(cx));
        self.failure.retry = Default::default();
        self.failure.diagnostics.cancel();
        self.cards = Default::default();
        self.draw_activity_border = false;
        if let Err(message) = result {
            self.status = message;
        }
        self.refresh_archived_reply(cx);
        cx.notify();
        false
    }

    fn render_snapshot(&mut self, data: &Value, cx: &mut Context<Self>) -> bool {
        let changed = self.sync_runtime_snapshot(data, cx);
        self.sync_live_output(data, cx);
        self.sync_turn_failure(data, cx);
        if changed {
            self.refresh_sidebar(cx);
        }
        self.finish_snapshot(data, changed, cx)
    }

    pub(crate) fn has_queued_input(data: &Value) -> bool {
        let current = data["pending_user_message"]["message_id"].as_str();
        data["agent_inputs"].as_array().is_some_and(|items| {
            items.iter().any(|item| {
                matches!(item["status"].as_str(), Some("waiting" | "dispatching" | "fallback_queued"))
                    && !Self::current_prompt_receipt(item, current)
            })
        })
    }

    fn sync_runtime_snapshot(&mut self, data: &Value, cx: &mut Context<Self>) -> bool {
        self.fork_available = data["fork_supported"] == true
            && data["status"] == "connected"
            && !Self::has_queued_input(data);
        if let Some(chat) = &self.selected {
            self.tasks.sync(chat.id, &data);
        }
        self.side.sync(&data, cx);
        self.delivery.sync(&data);
        self.sync_queue(data, cx);
        self.session_usage.live = data["usage"].clone();
        self.sync_selectors(&data);
        self.read_config_drift(data);
        self.history.sync_pending(&data, cx);
        let connecting = data["status"] == "connecting";
        let running = data["status"] == "prompting";
        if !running && self.failure.confirms_turn(&data) {
            if connecting {
                self.busy = true;
            } else {
                self.busy = false;
                self.failure.terminal_received = true;
            }
        }
        let changed = running != self.streaming;
        self.streaming = running;
        self.draw_activity_border = data["status"] == "prompting"
            && [
                "pending_permission",
                "pending_question",
                "pending_channel_confirmation",
            ]
            .iter()
            .all(|field| data[*field].is_null());
        if self.draw_activity_border {
            self.activity_label = crate::working_mark::phase(&data);
        }
        self.cards.sync(&data);
        self.sync_composer_activity(&data, cx);
        changed
    }

    fn sync_live_output(&mut self, data: &Value, cx: &mut Context<Self>) {
        let has_live_content = data["live_message"]["content"]
            .as_array()
            .is_some_and(|parts| !parts.is_empty());
        // 空闲快照可能比历史正文先到，只有归档成功后才交出当前显示的回复。
        if has_live_content && !self.tail.is_archived(&data) {
            self.tail.replace(&data, data["status"] == "prompting", cx);
        }
        self.history.set_live_visible(!self.tail.is_empty(), cx);
        self.history.tail_changed();
    }

    fn finish_snapshot(&mut self, data: &Value, changed: bool, cx: &mut Context<Self>) -> bool {
        let running = matches!(data["status"].as_str(), Some("connecting" | "prompting"));
        let queued = Self::has_queued_input(data);
        if !running && changed {
            self.refresh_archived_reply(cx);
        } else if !running && !queued && !self.busy
            && (!self.tail.is_empty() || self.history.pending_row().is_some()
                || (!self.history.fetching && !self.history.recently_loaded()))
        {
            self.load_history(false, cx);
        }
        cx.notify();
        running || self.busy || self.cards.waiting() || queued || self.delivery.awaiting_setup(self.tab_id())
    }

    fn sync_turn_failure(&mut self, data: &Value, cx: &mut Context<Self>) {
        self.failure.snapshot(data);
        self.refresh_failure_balance(cx);
        self.sync_request_status(data, cx);
    }

}
