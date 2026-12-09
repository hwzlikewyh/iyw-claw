use super::*;

struct PromptDelivery {
    id: i32,
    message_id: String,
    draft: PromptDraft,
    binding: String,
    baseline: Option<Value>,
    result: Result<Value, String>,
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
        self.composer_activity.update(cx,|s,cx|s.submitting(cx));
        self.status.clear();
        self.connection = Some(conn.clone());
        let api = self.api.clone().expect("connected workspace");
        cx.spawn_in(window, async move |view, cx| {
            let baseline = api.read_async::<Option<Value>>(
                cx.background_executor(), "acp_get_session_snapshot",
                json!({"connectionId":conn}),
            ).await.ok().flatten();
            let watching = view.update(cx, |s, cx| {
                s.observe_outgoing_prompt((item.id, &conn), baseline.as_ref(), cx)
            }).unwrap_or(false);
            if !watching { return; }
            let delivery_id = message_id.clone();
            let outgoing = draft.clone();
            let binding = conn.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    outgoing.prepared_blocks(&api, (item.id, &item.agent_type, &folder.path)).and_then(|blocks| {
                            api.call::<Value>(
                                "acp_prompt",
                                json!({"connectionId":conn,"folderId":folder.id,
                    "conversationId":item.id,"blocks":blocks,
                    "clientMessageId":message_id}),
                            )
                        })
                })
                .await;
            let _ = view.update_in(cx, |this, window, cx| {
                this.finish_prompt(PromptDelivery {
                    id: item.id, message_id: delivery_id, draft, binding, baseline, result,
                }, window, cx);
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
        &self,
        draft: &PromptDraft,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.draft.read(cx).content() == crate::composer_plugin::retained(&draft.content) {
            self.draft.update(cx, |input, cx| {
                input.set_value(draft.content.clone(), window, cx)
            });
        }
    }

    fn finish_prompt(
        &mut self,
        delivery: PromptDelivery,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let PromptDelivery { id, message_id, draft, binding, baseline, result } = delivery;
        if !self.active(id) || !self.failure.is_prompt(&message_id) {
            return;
        }
        // 完成事件已交付时，只释放本次附件；迟到回执不能恢复草稿或覆盖下一轮。
        if self.failure.terminal_received {
            self.retain_attachment_payloads(cx);
            self.refresh_archived_reply(cx);
            return;
        }
        self.busy = false;
        if self.connection.as_deref().is_some_and(|current| current != binding) {
            cx.notify();
            return;
        }
        match result {
            Ok(_) => {
                let queued = baseline.as_ref().and_then(|s|s["agent_inputs"].as_array())
                    .is_some_and(|items|items.iter().any(|item| matches!(item["status"].as_str(),
                        Some("waiting" | "dispatching" | "fallback_queued"))));
                let task = (!queued).then(||crate::composer_task::Mode::draft(draft.content.tokens())).flatten();
                self.tasks.accept(id,&binding,task);
                // 实时事件可能已经结束本轮，迟到的回执不能重新设置加载状态。
                self.observe(id, binding, cx);
                self.retain_attachment_payloads(cx);
                self.status.clear();
            }
            Err(message) => {
                self.watch.take();
                self.streaming = false;
                self.restore_failed_draft(&draft, window, cx);
                self.show_send_error(message, cx);
            }
        }
        self.load_history(false, cx);
        self.refresh_sidebar(cx);
        cx.notify();
    }
}
