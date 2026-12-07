use super::*;
#[path="settings_memory_source.rs"]mod source;
pub(super) struct History {
    api: Service,
    owner: WeakEntity<Memory>,
    id: String,
    history: Vec<Value>,
    receipts: Vec<Value>,
    loading: bool,
    busy: bool,
    error: Option<String>,
}
impl History {
    pub(super) fn open(
        api: Service,
        owner: WeakEntity<Memory>,
        id: String,
        w: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| {
            let mut s = Self {
                api,
                owner,
                id,
                history: vec![],
                receipts: vec![],
                loading: false,
                busy: false,
                error: None,
            };
            s.load(cx);
            s
        });
        w.open_dialog(cx, move |dialog, w, _| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            dialog
                .title(label(&["authority", "history"]))
                .w((w.viewport_size().width - px(32.)).min(px(672.)))
                .child(view.clone())
        });
    }
    fn load(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        let (api, id) = (self.api.clone(), self.id.clone());
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let history =
                        api.call::<Vec<Value>>("get_user_memory_history", json!({"id":id}))?;
                    let receipts =
                        api.call::<Vec<Value>>("get_user_memory_receipts", json!({"id":id}))?;
                    Ok::<_, String>((history, receipts))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.loading = false;
                match result {
                    Ok((history, receipts)) => {
                        s.history = history;
                        s.receipts = receipts;
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn feedback(&mut self, request: Value, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>("record_memory_recall_feedback", json!({"request":request}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(_) => s.load(cx),
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn revision(&self, (index, entry): (usize, &Value), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let state = entry["state"].as_str().unwrap_or_default();
        let translated = label(&["authority", state]);
        let mut body = v_flex()
            .gap_2()
            .py_3()
            .border_b_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(format!("v{}", value(entry, "revision")))
                    .child(value(entry, "recordedAt"))
                    .child(if translated.is_empty() {
                        state.into()
                    } else {
                        translated
                    }),
            )
            .child(div().text_sm().line_height(rems(1.25)).child(
                if entry["item"]["redacted"] == true {
                    label(&["authority", "redacted"])
                } else {
                    entry["item"]["item"]["content"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned()
                },
            ));
        if let Some(date) = entry["item"]["item"]["valid_to"].as_str() {
            body = body.child(
                form::status(
                    &format!("{}: {date}", label(&["authority", "validTo"])),
                    false,
                    cx,
                )
                .text_xs(),
            );
        }
        for relation in entry["item"]["relations"].as_array().into_iter().flatten() {
            body = body.child(
                form::status(
                    &format!(
                        "{}: {}",
                        value(relation, "relation"),
                        value(relation, "target_id")
                    ),
                    false,
                    cx,
                )
                .text_xs()
                .font_family(cx.theme().mono_font_family.clone()),
            );
        }
        for (source_index, source) in entry["sources"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
        {
            if source["conversation"].is_object() {
                let conversation = source["conversation"].clone();
                let title = conversation["title"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| label(&["authority", "sourceConversation"]));
                let caption = format!(
                    "{title} · {} {}",
                    label(&["authority", "turn"]),
                    value(source, "turnNonce")
                );
                let owner = self.owner.clone();
                body = body.child(
                    Button::new(SharedString::from(format!(
                        "memory-source-{index}-{source_index}"
                    )))
                    .link()
                    .px_0()
                    .h_auto()
                    .text_xs()
                    .icon(IconName::ExternalLink)
                    .label(caption)
                    .on_click(move |_, w, cx| {
                        let _ =
                            owner.update(cx, |s, cx| s.open_source(conversation.clone(), w, cx));
                    }),
                );
            } else {
                body = body.child(
                    form::status(
                        &format!(
                            "{}{}",
                            value(source, "sourceId"),
                            if source["availability"] == "deleted_or_missing" {
                                format!("  {}", label(&["authority", "sourceUnavailable"]))
                            } else {
                                String::new()
                            }
                        ),
                        false,
                        cx,
                    )
                    .text_xs(),
                );
            }
        }
        body
    }
    fn receipt(&self, (index, receipt): (usize, &Value), cx: &Context<Self>) -> Div {
        let versions = receipt["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|item| value(item, "revision"))
            .collect::<Vec<_>>()
            .join(", ");
        let text = format!(
            "{} · {} · v{versions}{}",
            value(receipt, "recordedAt"),
            label(&["authority", "delivered"]),
            if receipt["turnNonce"].is_null() {
                String::new()
            } else {
                format!(
                    " · {} {}",
                    label(&["authority", "turn"]),
                    value(receipt, "turnNonce")
                )
            }
        );
        let mut actions = h_flex().mt_1().gap_1();
        let id = receipt["items"][0]["recordId"].clone();
        for (verdict, icon) in [
            ("used", IconName::Check),
            ("irrelevant", IconName::X),
            ("outdated", IconName::Clock3),
        ] {
            let request = json!({"receiptId":receipt["id"],"recordId":id,"verdict":verdict});
            let active = receipt["feedback"] == verdict;
            actions = actions.child(
                Button::new(SharedString::from(format!(
                    "memory-receipt-{index}-{verdict}"
                )))
                .size_9()
                .rounded(px(26.))
                .icon(icon)
                .accessibility_label(label(&["authority", verdict]))
                .when(active, |b| b.secondary())
                .when(!active, |b| b.ghost())
                .disabled(self.busy || id.is_null())
                .on_click(cx.listener(move |s, _, _, cx| s.feedback(request.clone(), cx))),
            );
        }
        v_flex()
            .text_xs()
            .text_color(Colors::get(cx).muted_fg)
            .child(text)
            .child(actions)
    }
}
impl Render for History {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex().gap_4().child(
            form::status(&self.id, false, cx)
                .text_xs()
                .font_family(cx.theme().mono_font_family.clone()),
        );
        if self.loading {
            body = body.child(form::status(&label(&["authority", "loading"]), false, cx));
        } else if let Some(error) = &self.error {
            body = body.child(form::status(error, true, cx));
        } else {
            if self.history.is_empty() {
                body = body.child(form::status(&label(&["authority", "noHistory"]), false, cx));
            }
            body = body
                .children(
                    self.history
                        .iter()
                        .enumerate()
                        .map(|(index, entry)| self.revision((index, entry), cx)),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label(&["authority", "receipts"])),
                );
            if self.receipts.is_empty() {
                body = body
                    .child(form::status(&label(&["authority", "noReceipts"]), false, cx).text_xs());
            } else {
                body = body.child(
                    v_flex().gap_2().children(
                        self.receipts
                            .iter()
                            .enumerate()
                            .map(|(index, receipt)| self.receipt((index, receipt), cx)),
                    ),
                );
            }
        }
        div()
            .id("memory-history-scroll")
            .max_h((w.viewport_size().height * 0.85 - px(100.)).max(px(160.)))
            .overflow_y_scroll()
            .child(body)
    }
}
fn value(data: &Value, key: &str) -> String {
    match &data[key] {
        Value::String(value) => value.clone(),
        Value::Null => "—".into(),
        value => value.to_string(),
    }
}
