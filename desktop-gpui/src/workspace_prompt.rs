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
        self.status = "正在发送…".into();
        self.connection = Some(conn.clone());
        let api = self.api.clone().expect("connected workspace");
        cx.spawn_in(window, async move |view, cx| {
            let blocks = draft.blocks.clone();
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
                        crate::attachment::wire_blocks(&api, blocks).and_then(|blocks| {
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
            self.failure.snapshot(baseline);
            self.failure.begin(&draft);
            self.snapshot_after = baseline["event_seq"].as_u64();
        }
        match result.1 {
            Ok(_) => {
                self.streaming = true;
                self.observe(id, binding, cx);
                if self.draft.read(cx).content() == draft.content {
                    self.draft.update(cx, |s, cx| s.set_value("", window, cx));
                }
                self.retain_attachment_payloads(cx);
                self.status.clear();
            }
            Err(message) => self.show_send_error(message),
        }
        self.load_history(false, cx);
        self.refresh_sidebar(cx);
        cx.notify();
    }
}
