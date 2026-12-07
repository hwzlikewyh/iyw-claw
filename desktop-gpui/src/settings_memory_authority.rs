use super::*;
impl Panel {
    pub(super) fn authority_view(&self, cx: &Context<Self>) -> Div {
        let mode = self.data["mode"].as_str().unwrap_or("legacy");
        let actions = h_flex()
            .flex_wrap()
            .gap_2()
            .when(mode != "active", |v| {
                v.child(
                    Button::new("prepare-memory-authority")
                        .outline()
                        .h_8()
                        .px_3()
                        .rounded(px(26.))
                        .text_sm()
                        .label(label(&["authority", "prepare"]))
                        .disabled(self.locked(cx) || self.data.is_null())
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.operate(("prepare_user_memory_authority", json!({})), true, cx)
                        })),
                )
            })
            .when(mode == "shadow", |v| {
                v.child(
                    Button::new("activate-memory-authority")
                        .primary()
                        .h_8()
                        .px_3()
                        .rounded(px(26.))
                        .text_sm()
                        .label(label(&["authority", "activate"]))
                        .disabled(self.locked(cx))
                        .on_click(cx.listener(|s, _, w, cx| s.confirm_authority(w, cx))),
                )
            })
            .child(self.refresh_button("authority", cx));
        let mut body = section(cx).child(heading(
            &label(&["authority", "title"]),
            Some(IconName::Database),
            actions,
            cx,
        ));
        if self.data.is_null() {
            return body
                .child(form::status(&label(&["authority", "loading"]), false, cx).text_xs());
        }
        body = body.child(
            v_flex()
                .gap_2()
                .text_xs()
                .line_height(rems(1.))
                .text_color(Colors::get(cx).muted_fg)
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_4()
                        .gap_y_1()
                        .child(label(&["authority", mode]))
                        .children(
                            [
                                ("records", "records"),
                                ("revisions", "revisions"),
                                ("pending", "pendingProjections"),
                            ]
                            .map(|(caption, key)| {
                                div().child(format!(
                                    "{}: {}",
                                    label(&["authority", caption]),
                                    value(&self.data, key)
                                ))
                            }),
                        ),
                )
                .child(
                    h_flex().flex_wrap().gap_3().children(
                        self.data["counts"]
                            .as_object()
                            .into_iter()
                            .flatten()
                            .map(|(key, value)| div().child(format!("{key}: {value}"))),
                    ),
                ),
        );
        if let Some(path) = self.data["backupPath"].as_str() {
            body = body.child(
                form::status(
                    &format!("{}: {path}", label(&["authority", "backup"])),
                    false,
                    cx,
                )
                .text_xs(),
            );
        }
        if let Some(files) = self.data["externalChanges"]
            .as_array()
            .filter(|v| !v.is_empty())
        {
            let files = files
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            body = body.child(
                form::status(
                    &format!("{}: {files}", label(&["authority", "externalConflict"])),
                    false,
                    cx,
                )
                .text_xs()
                .text_color(rgb(0xb45309)),
            );
        }
        body
    }
    fn confirm_authority(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        w.open_dialog(cx, move |dialog, _, cx| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            let Some(panel) = owner.upgrade() else {
                return dialog;
            };
            let state = panel.read(cx);
            let action = owner.clone();
            dialog
                .title(label(&["authority", "activate"]))
                .child(form::status(
                    &label(&["authority", "activateWarning"]),
                    false,
                    cx,
                ))
                .child(
                    Button::new("confirm-memory-authority")
                        .primary()
                        .h_9()
                        .px_3()
                        .rounded(px(26.))
                        .label(label(&["authority", "activate"]))
                        .disabled(state.busy || state.data["revision"].is_null())
                        .on_click(move |_, w, cx| {
                            let _ = action.update(cx, |s, cx| s.activate_authority(w, cx));
                        }),
                )
                .children(
                    state
                        .error
                        .as_ref()
                        .map(|e| form::status(e, true, cx).text_xs()),
                )
        });
    }
    fn activate_authority(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.locked(cx) || self.data["revision"].is_null() {
            return;
        }
        self.busy = true;
        self.error = None;
        let (api, revision) = (self.api.clone(), self.data["revision"].clone());
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>(
                        "activate_user_memory_authority",
                        json!({"request":{"expectedRevision":revision}}),
                    )
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(value) => {
                        s.apply(value);
                        w.close_dialog(cx);
                        changed(&s.owner, cx);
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
