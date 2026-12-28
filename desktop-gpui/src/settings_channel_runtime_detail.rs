use super::*;
pub(super) struct Detail {
    pub(super) host: Host,
    owner: WeakEntity<Runtime>,
    channel: i64,
    id: i64,
    fallback: Value,
    runtime: Value,
    snapshot: Value,
    pub(super) history: crate::transcript::History,
    pub(super) live: crate::live_reply::LiveReply,
    pub(super) loading: bool,
    pub(super) older: bool,
    error: Option<String>,
    pub(super) history_error: Option<String>,
    poll: Option<Task<()>>,
    visible: bool,
    deliveries: bool,
}
impl Detail {
    pub(super) fn new(
        (host, owner, channel, item): (Host, WeakEntity<Runtime>, i64, Value),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let id = item["conversationId"].as_i64().unwrap_or_default();
        cx.observe_window_visibility(w, |s, _, w, cx| {
            s.visible = w.is_visible();
            if s.visible {
                s.load(false, cx);
            }
            cx.notify();
        })
        .detach();
        let mut s = Self {
            host,
            owner,
            channel,
            id,
            fallback: item,
            runtime: Value::Null,
            snapshot: Value::Null,
            history: Default::default(),
            live: Default::default(),
            loading: false,
            older: false,
            error: None,
            history_error: None,
            poll: None,
            visible: w.is_visible(),
            deliveries: false,
        };
        s.poll = Some(cx.spawn(async move |view, cx| loop {
            cx.background_executor().timer(INTERVAL).await;
            if view
                .update(cx, |s, cx| {
                    if s.visible {
                        s.load(false, cx);
                    }
                })
                .is_err()
            {
                break;
            }
        }));
        s.load(false, cx);
        s
    }
    pub(super) fn load(&mut self, older: bool, cx: &mut Context<Self>) {
        if self.loading || self.older {
            return;
        }
        let before = self.history.first();
        if older && before == 0 {
            return;
        }
        if older {
            self.older = true;
        } else {
            self.loading = true;
        }
        let (api, id, channel) = (self.host.api.clone(), self.id, self.channel);
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let runtime = if older {
                        Ok(Value::Null)
                    } else {
                        api.call::<Value>(
                            "get_chat_channel_conversation_runtime",
                            json!({"params":{"channelId":channel,"conversationId":id}}),
                        )
                    };
                    let history = api.history_sized(id as i32, (older.then_some(before), false))
                        .map(|(data, bytes)| crate::transcript::PreparedPage::read(data, bytes, None));
                    (runtime, history)
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.loading = false;
                s.older = false;
                if !older {
                    match result.0 {
                        Ok(runtime) => {
                            s.retain_snapshot(&runtime);
                            s.runtime = runtime;
                            s.error = None;
                        }
                        Err(error) => s.error = Some(error),
                    }
                }
                match result.1 {
                    Ok(mut page) => {
                        s.history.update(&mut page, older, cx);
                        s.history_error = None;
                        s.sync_live(&page.data, cx);
                    }
                    Err(error) => s.history_error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn retain_snapshot(&mut self, runtime: &Value) {
        let next = &runtime["snapshot"];
        if next["live_message"].is_object() {
            self.snapshot = next.clone();
        } else if !next.is_null()
            && (next["connection_id"] != self.snapshot["connection_id"]
                || next["turn_generation"] != self.snapshot["turn_generation"])
        {
            self.snapshot = Value::Null;
        } else if self.snapshot.is_object() {
            self.snapshot["status"] = next["status"].as_str().unwrap_or("disconnected").into();
        }
    }
    fn sync_live(&mut self, page: &Value, cx: &mut App) {
        let streaming = self.snapshot["status"] == "prompting";
        if !self.snapshot.is_null() {
            self.live.replace(&self.snapshot, false, cx);
        }
        if !streaming && !self.live.waiting_for_archive(page, cx) {
            self.live.clear();
        }
        self.history
            .set_live_visible(streaming && !self.live.is_empty(), cx);
        if !self.snapshot.is_null() {
            self.history.sync_pending(&self.snapshot, cx);
        }
        self.history.tail_changed();
    }
    fn item(&self) -> &Value {
        if self.runtime["conversation"].is_object() {
            &self.runtime["conversation"]
        } else {
            &self.fallback
        }
    }
    fn header(&self, w: &Window, cx: &Context<Self>) -> Div {
        let item = self.item();
        let c = Colors::get(cx);
        let owner = self.owner.clone();
        let title = item["title"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| label(&["runtime", "untitled"]));
        let open = item.clone();
        let host = self.host.clone();
        let width = f32::from(w.viewport_size().width)
            - if w.viewport_size().width >= px(768.) {
                248.
            } else {
                40.
            };
        let actions = h_flex()
            .gap_1()
            .when(width < 1024., |v| {
                v.child(
                    Button::new("channel-transcript-back")
                        .ghost()
                        .h_8()
                        .px_3()
                        .rounded(px(26.))
                        .icon(IconName::ArrowLeft)
                        .label(label(&["runtime", "back"]))
                        .on_click(move |_, _, cx| {
                            let _ = owner.update(cx, |s, cx| {
                                s.selected = None;
                                s.detail = None;
                                cx.notify();
                            });
                        }),
                )
            })
            .child(
                Button::new("channel-transcript-refresh")
                    .ghost()
                    .size_8()
                    .rounded(px(26.))
                    .icon(IconName::RefreshCw)
                    .accessibility_label(label(&["runtime", "refresh"]))
                    .tooltip(label(&["runtime", "refresh"]))
                    .on_click(cx.listener(|s, _, _, cx| s.load(false, cx))),
            )
            .child(
                Button::new("channel-open-conversation")
                    .outline()
                    .h_8()
                    .px_3()
                    .rounded(px(26.))
                    .text_sm()
                    .icon(IconName::ExternalLink)
                    .label(label(&["runtime", "openConversation"]))
                    .on_click(move |_, _, cx| host.open_conversation(open.clone(), cx)),
            );
        v_flex()
            .p_4()
            .gap_3()
            .border_b_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(actions),
            )
            .child(self.activity(cx))
    }
    fn activity(&self, cx: &App) -> Div {
        let item = self.item();
        let sampled =
            crate::turn_completion::millis(&self.runtime["sampledAt"]).unwrap_or_default();
        let age = |key: &str| {
            (sampled - crate::turn_completion::millis(&item[key]).unwrap_or(sampled)).max(0) / 1000
        };
        let agent = item["agentType"].as_str().unwrap_or_default();
        let mut body = v_flex()
            .gap_1()
            .text_xs()
            .line_height(rems(1.))
            .child(div().font_weight(FontWeight::MEDIUM).child(label(&[
                "runtime",
                "phases",
                if self.error.is_some() {
                    "unknown"
                } else {
                    item["phase"].as_str().unwrap_or("unknown")
                },
            ])))
            .child(
                form::status(
                    &format!(
                        "{} · {}{}",
                        crate::session_manager::builtin_name(agent).unwrap_or("智能体"),
                        item["model"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                            .unwrap_or_else(|| label(&["runtime", "unknownModel"])),
                        if item["startedAt"].is_string() && active(item) {
                            format!(
                                " · {}",
                                label(&["runtime", "elapsed"])
                                    .replace("{seconds}", &age("startedAt").to_string())
                            )
                        } else {
                            String::new()
                        }
                    ),
                    false,
                    cx,
                )
                .text_xs(),
            );
        if item["lastActivityAt"].is_string() {
            body = body.child(
                form::status(
                    &label(&["runtime", "lastActivity"])
                        .replace("{seconds}", &age("lastActivityAt").to_string()),
                    false,
                    cx,
                )
                .text_xs(),
            );
        }
        if let Some(tool) = item["currentTool"].as_str() {
            body = body.child(div().truncate().child(tool.to_owned()));
        }
        if let Some(error) = self.error.as_deref().or_else(|| item["error"].as_str()) {
            body = body.child(form::status(error, true, cx).text_xs());
        }
        if waiting(item) {
            body = body.child(
                form::status(&label(&["runtime", "answerInConversation"]), false, cx).text_xs(),
            );
        }
        body
    }
    fn delivery_view(&self, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        let mut body = v_flex()
            .gap_2()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(c.border)
            .text_xs()
            .child(
                Button::new("channel-delivery-results")
                    .ghost()
                    .h_6()
                    .px_0()
                    .text_xs()
                    .label(label(&["runtime", "deliveries"]))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.deliveries = !s.deliveries;
                        cx.notify();
                    })),
            );
        if self.deliveries {
            let rows = self.runtime["deliveries"]
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default();
            if rows.is_empty() {
                body = body.child(
                    form::status(&label(&["runtime", "noDelivery"]), false, cx)
                        .py_2()
                        .text_xs(),
                );
            }
            for row in rows {
                let status = row["status"]
                    .as_str()
                    .filter(|v| matches!(*v, "sent" | "failed" | "queued"))
                    .unwrap_or("unknown");
                body = body.child(
                    v_flex()
                        .gap_1()
                        .child(format!(
                            "{} · {}",
                            label(&["runtime", "delivery", status]),
                            text_value(row, "created_at")
                        ))
                        .child(
                            form::status(&text_value(row, "content_preview"), false, cx).text_xs(),
                        )
                        .when(row["error_detail"].is_string(), |v| {
                            v.child(
                                form::status(&text_value(row, "error_detail"), true, cx).text_xs(),
                            )
                        }),
                );
            }
        }
        div()
            .id("channel-deliveries-scroll")
            .max_h(rems(10.))
            .overflow_y_scroll()
            .child(body)
            .into_any_element()
    }
}
impl Render for Detail {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .min_w_0()
            .flex_1()
            .h((w.viewport_size().height * 0.7).max(rems(32.).to_pixels(w.rem_size())))
            .child(self.header(w, cx))
            .children(
                self.history_error
                    .as_ref()
                    .map(|e| form::status(e, true, cx).px_4().py_2().text_xs()),
            )
            .child(self.transcript(w, cx))
            .child(self.delivery_view(cx))
    }
}
impl Host {
    fn open_conversation(&self, item: Value, cx: &mut App) {
        let (api, workspace, main) = (self.api.clone(), self.workspace.clone(), self.main);
        cx.spawn(async move |cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let page = api.history(
                        item["conversationId"].as_i64().unwrap_or_default() as i32,
                        (None, false),
                    )?;
                    let conversation = serde_json::from_value::<crate::service::Conversation>(
                        page["summary"].clone(),
                    )
                    .map_err(|e| e.to_string())?;
                    let project = api.call::<crate::service::Project>(
                        "get_folder",
                        json!({"folderId":conversation.folder_id}),
                    )?;
                    Ok::<_, String>((project, conversation))
                })
                .await;
            let _ = main.update(cx, |_, w, cx| {
                let _ = workspace.update(cx, |s, cx| match result {
                    Ok((project, conversation)) => {
                        s.show_sidebar_session(project, conversation, w, cx);
                        w.activate_window();
                    }
                    Err(error) => {
                        s.status = error;
                        cx.notify();
                    }
                });
            });
        })
        .detach();
    }
}
