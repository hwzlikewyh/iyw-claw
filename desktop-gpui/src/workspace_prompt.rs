use super::*;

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
            let outgoing = draft.clone();
            let binding = conn.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    let baseline = api
                        .call::<Option<Value>>(
                            "acp_get_session_snapshot",
                            json!({"connectionId":conn}),
                        )
                        .ok()
                        .flatten();
                    let response =
                        outgoing.prepared_blocks(&api, (item.id, &item.agent_type, &folder.path)).and_then(|blocks| {
                            api.call::<Value>(
                                "acp_prompt",
                                json!({"connectionId":conn,"folderId":folder.id,
                    "conversationId":item.id,"blocks":blocks,
                    "clientMessageId":message_id}),
                            )
                        });
                    (baseline, response)
                })
                .await;
            let _ = view.update_in(cx, |this, window, cx| {
                this.finish_prompt((item.id, draft, binding, result), window, cx);
            });
        })
        .detach();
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
        delivery: (
            i32,
            PromptDraft,
            String,
            (Option<Value>, Result<Value, String>),
        ),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (id, draft, binding, result) = delivery;
        self.busy = false;
        if !self.active(id) {
            return;
        }
        if let Some(baseline) = &result.0 {
            self.failure.baseline(baseline);
            self.snapshot_after = baseline["event_seq"].as_u64();
        }
        match result.1 {
            Ok(_) => {
                self.failure.accepted(&binding, result.0.as_ref());
                let queued = result.0.as_ref().and_then(|s|s["agent_inputs"].as_array())
                    .is_some_and(|items|items.iter().any(|item| matches!(item["status"].as_str(),
                        Some("waiting" | "dispatching" | "fallback_queued"))));
                let task = (!queued).then(||crate::composer_task::Mode::draft(draft.content.tokens())).flatten();
                self.tasks.accept(id,&binding,task);
                self.streaming = true;
                self.observe(id, binding, cx);
                self.retain_attachment_payloads(cx);
                self.status.clear();
            }
            Err(message) => {
                self.restore_failed_draft(&draft, window, cx);
                self.show_send_error(message, cx);
            }
        }
        self.load_history(false, cx);
        self.refresh_sidebar(cx);
        cx.notify();
    }
}
