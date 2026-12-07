use super::*;
pub(super) struct Migration {
    api: Service,
    owner: WeakEntity<Memory>,
    data: Value,
    busy: bool,
    error: Option<String>,
}
impl Migration {
    pub(super) fn open(api: Service, owner: WeakEntity<Memory>, w: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| {
            let mut s = Self {
                api,
                owner,
                data: Value::Null,
                busy: false,
                error: None,
            };
            s.load(false, cx);
            s
        });
        w.open_dialog(cx, move |dialog, w, _| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            dialog
                .title(label(&["maintenance", "preview"]))
                .w((w.viewport_size().width - px(32.)).min(px(768.)))
                .child(view.clone())
        });
    }
    fn load(&mut self, convert: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        let (api, revision) = (self.api.clone(), self.data["sourceRevision"].clone());
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if convert {
                        let _: Value = api.call(
                            "reconcile_user_memory_migration",
                            json!({"request":{"expectedRevision":revision}}),
                        )?;
                    }
                    api.call::<Value>("preview_user_memory_migration", json!({}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                s.busy = false;
                match result {
                    Ok(value) => {
                        s.data = value;
                        if convert {
                            changed(&s.owner, cx);
                        }
                    }
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
impl Render for Migration {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let mut body = v_flex().gap_4().child(form::status(
            &label(&["maintenance", "previewDescription"]),
            false,
            cx,
        ));
        if self.data.is_null() {
            body =
                body.child(form::status(&label(&["maintenance", "loading"]), false, cx).text_xs());
        }
        body = body.child(
            h_flex().flex_wrap().gap_3().text_xs().children(
                self.data["counts"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(key, value)| div().child(format!("{key}: {value}"))),
            ),
        );
        for warning in self.data["warnings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            let text = if let Some(path) = warning.strip_prefix("unreadable:") {
                format!("{}: {path}", label(&["maintenance", "unreadable"]))
            } else {
                label(&["maintenance", warning])
            };
            body = body.child(
                form::status(&text, false, cx)
                    .text_xs()
                    .text_color(rgb(0xb45309)),
            );
        }
        let unparsed = self.data["unparsedLines"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if !unparsed.is_empty() {
            let lines = unparsed.iter().map(|line| {
                v_flex()
                    .gap_1()
                    .py_2()
                    .text_xs()
                    .border_b_1()
                    .border_color(c.border)
                    .child(
                        form::status(
                            &label(&["maintenance", "lineNumber"])
                                .replace("{line}", &value(line, "lineNumber")),
                            false,
                            cx,
                        )
                        .text_xs(),
                    )
                    .child(
                        line["content"]
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| label(&["maintenance", "redacted"])),
                    )
            });
            body = body.child(
                div()
                    .id("memory-unparsed-lines")
                    .max_h(rems(12.))
                    .overflow_y_scroll()
                    .border_y_1()
                    .border_color(c.border)
                    .child(v_flex().children(lines)),
            );
            body = body.child(
                Button::new("convert-memory-legacy")
                    .primary()
                    .h_9()
                    .px_3()
                    .rounded(px(26.))
                    .icon(IconName::WandSparkles)
                    .label(label(&["maintenance", "convertLegacy"]))
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, _, cx| s.load(true, cx))),
            );
        }
        for record in self.data["records"].as_array().into_iter().flatten() {
            body = body.child(
                v_flex()
                    .gap_1()
                    .py_3()
                    .border_b_1()
                    .border_color(c.border)
                    .child(
                        div().text_sm().line_height(rems(1.25)).child(
                            record["content"]
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| label(&["maintenance", "redacted"])),
                        ),
                    )
                    .child(
                        form::status(
                            &format!(
                                "{} · {} · {}",
                                value(record, "kind"),
                                value(record, "state"),
                                value(record, "scopeType")
                            ),
                            false,
                            cx,
                        )
                        .text_xs(),
                    )
                    .when(
                        record["scopeKey"].as_str().is_some_and(|s| !s.is_empty()),
                        |v| v.child(form::status(&value(record, "scopeKey"), false, cx).text_xs()),
                    )
                    .child(
                        form::status(&value(record, "id"), false, cx)
                            .text_size(rems(0.6875))
                            .font_family(cx.theme().mono_font_family.clone()),
                    ),
            );
        }
        div()
            .id("memory-migration-preview")
            .max_h((w.viewport_size().height * 0.85 - px(100.)).max(px(160.)))
            .overflow_y_scroll()
            .child(
                body.children(
                    self.error
                        .as_ref()
                        .map(|error| form::status(error, true, cx).text_xs()),
                ),
            )
    }
}
