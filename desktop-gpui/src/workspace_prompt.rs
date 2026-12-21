use super::*;

struct PromptDelivery {
    id: i32,
    message_id: String,
    draft: PromptDraft,
    binding: String,
    baseline: Option<Value>,
    latest: Option<Value>,
    result: Result<Value, String>,
}

impl PromptDelivery {
    fn send(
        api: crate::service::Service,
        (item, folder, binding, draft, message_id): (
            Conversation,
            Project,
            String,
            PromptDraft,
            String,
        ),
        baseline: Option<Value>,
    ) -> Self {
        let result = draft
            .prepared_blocks(&api, (item.id, &item.agent_type, &folder.path))
            .and_then(|blocks| {
                let request = json!({
                    "connectionId": binding, "folderId": folder.id, "conversationId": item.id,
                    "blocks": blocks, "clientMessageId": message_id,
                });
                api.call("acp_prompt", request)
            });
        let mut delivery = Self {
            id: item.id,
            message_id,
            draft,
            binding,
            baseline,
            latest: None,
            result,
        };
        delivery.reconcile(&api);
        delivery
    }

    fn reconcile(&mut self, api: &crate::service::Service) {
        let Err(message) = &self.result else { return };
        if !is_active_turn_conflict(message) && !prompt_timed_out(message) {
            return;
        }
        self.latest = api
            .call::<Option<Value>>(
                "acp_get_session_snapshot",
                json!({"connectionId": self.binding}),
            )
            .ok()
            .flatten();
        // 回执超时后只凭本次消息 ID 确认接收，避免把别的窗口的任务当成本轮。
        if self.latest.as_ref().is_some_and(|snapshot| {
            snapshot["pending_user_message"]["message_id"] == self.message_id
        }) {
            self.result = Ok(Value::Null);
        }
    }
}

fn is_active_turn_conflict(message: &str) -> bool {
    message == "turn_in_progress" || message.contains("turn already in progress")
}

fn prompt_timed_out(message: &str) -> bool {
    message.starts_with("acp_prompt") && message.contains("timeout")
}

impl Workspace {
    pub(super) fn prompt(
        &mut self,
        request: (Conversation, Project, String, PromptDraft, String),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (item, folder, conn, draft, message_id) = request;
        self.busy = true;
        self.composer_activity.update(cx, |s, cx| s.submitting(cx));
        self.status.clear();
        self.connection = Some(conn.clone());
        let api = self.api.clone().expect("connected workspace");
        cx.spawn_in(window, async move |view, cx| {
            let baseline = api
                .read_async::<Option<Value>>(
                    cx.background_executor(),
                    "acp_get_session_snapshot",
                    json!({"connectionId":conn}),
                )
                .await
                .ok()
                .flatten();
            let watching = view
                .update(cx, |s, cx| {
                    s.observe_outgoing_prompt((item.id, &conn), baseline.as_ref(), cx)
                })
                .unwrap_or(false);
            if !watching {
                return;
            }
            let delivery = cx
                .background_executor()
                .spawn(async move {
                    PromptDelivery::send(api, (item, folder, conn, draft, message_id), baseline)
                })
                .await;
            let _ = view.update_in(cx, |this, window, cx| {
                this.finish_prompt(delivery, window, cx);
            });
        })
        .detach();
    }

    fn observe_outgoing_prompt(
        &mut self,
        (id, binding): (i32, &str),
        baseline: Option<&Value>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.active(id) || self.connection.as_deref() != Some(binding) {
            return false;
        }
        if let Some(data) = baseline {
            self.failure.baseline(data);
            self.snapshot_after = data["event_seq"].as_u64();
        }
        self.failure.accepted(binding, baseline);
        // 请求回执可能晚于实际输出，先订阅并用发送前游标隔离上一轮快照。
        self.observe(id, binding.to_owned(), cx);
        true
    }

    pub(super) fn restore_failed_draft(
        &mut self,
        draft: &PromptDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.draft.read(cx).content() == crate::composer_plugin::retained(&draft.content) {
            self.set_draft_content(draft.content.clone(), window, cx);
        }
    }

    fn finish_prompt(
        &mut self,
        delivery: PromptDelivery,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.active(delivery.id) || !self.failure.is_prompt(&delivery.message_id) {
            return;
        }
        if self
            .connection
            .as_ref()
            .is_some_and(|id| id != &delivery.binding)
        {
            return;
        }
        if delivery
            .result
            .as_ref()
            .is_err_and(|e| is_active_turn_conflict(e))
        {
            self.recover_conflict(delivery, window, cx);
            return;
        }
        // 完成事件已交付时，只释放本次附件；迟到回执不能恢复草稿或覆盖下一轮。
        if self.failure.terminal_received {
            self.retain_attachment_payloads(cx);
            self.refresh_archived_reply(cx);
            return;
        }
        self.busy = false;
        if let Err(message) = delivery.result {
            self.watch.take();
            self.streaming = false;
            self.restore_failed_draft(&delivery.draft, window, cx);
            self.show_send_error(message, cx);
        } else {
            self.accept_prompt(delivery, cx);
        }
        self.load_history(false, cx);
        self.refresh_sidebar(cx);
        cx.notify();
    }

    fn accept_prompt(&mut self, delivery: PromptDelivery, cx: &mut Context<Self>) {
        let queued = delivery
            .baseline
            .as_ref()
            .is_some_and(Self::has_queued_input);
        let task = (!queued)
            .then(|| crate::composer_task::Mode::draft(delivery.draft.content.tokens()))
            .flatten();
        self.tasks.accept(delivery.id, &delivery.binding, task);
        if let Some(snapshot) = delivery.latest {
            self.apply_snapshot(Ok(Some(&snapshot)), cx);
        }
        self.observe(delivery.id, delivery.binding, cx);
        self.retain_attachment_payloads(cx);
        self.status.clear();
    }

    fn recover_conflict(
        &mut self,
        delivery: PromptDelivery,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        self.failure = Default::default();
        self.history.clear_pending();
        self.restore_failed_draft(&delivery.draft, window, cx);
        self.snapshot_after = None;
        self.composer_activity.update(cx, |s, cx| s.reset(cx));
        if let Some(snapshot) = delivery.latest {
            self.apply_snapshot(Ok(Some(&snapshot)), cx);
        }
        self.status = "发送时已有任务在执行，这条消息未发送。".into();
        self.retain_attachment_payloads(cx);
        self.observe(delivery.id, delivery.binding, cx);
        cx.notify();
    }
}
