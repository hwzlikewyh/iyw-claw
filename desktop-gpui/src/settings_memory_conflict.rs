use super::*;
pub(super) struct Conflict {
    api: Service,
    owner: WeakEntity<Panel>,
    file: Value,
    revision: Value,
    action: &'static str,
    busy: bool,
    error: Option<String>,
}
impl Conflict {
    pub(super) fn open(
        (api, owner): (Service, WeakEntity<Panel>),
        (file, revision): (Value, Value),
        w: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|_| Self {
            api,
            owner,
            file,
            revision,
            action: "keep_current",
            busy: false,
            error: None,
        });
        w.open_dialog(cx, move |dialog, w, _| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            dialog
                .title(label(&["reconcile", "compare"]))
                .w(w.viewport_size().width.min(px(800.)) - px(32.))
                .child(view.clone())
        });
    }
    fn apply(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy || (self.action == "import_paused" && self.file["importAllowed"] != true) {
            return;
        }
        self.busy = true;
        self.error = None;
        let (api, request) = (
            self.api.clone(),
            json!({"expectedRevision":self.revision,"name":self.file["name"],"action":self.action}),
        );
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>("resolve_user_memory_file", json!({"request":request}))
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(_) => {
                        let _ = s.owner.update(cx, |panel, cx| {
                            panel.load(cx);
                            changed(&panel.owner, cx);
                        });
                        w.close_dialog(cx);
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
impl Render for Conflict {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let mut body = v_flex()
            .gap_3()
            .child(form::status(&value(&self.file, "name"), false, cx));
        if self.file["redacted"] == true {
            body = body.child(form::status(&label(&["reconcile", "redacted"]), false, cx));
        } else {
            body = body.child(
                div()
                    .grid()
                    .grid_cols(if w.viewport_size().width >= px(640.) {
                        2
                    } else {
                        1
                    })
                    .gap_3()
                    .children(["current", "external"].map(|key| {
                        v_flex()
                            .min_w_0()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(label(&["reconcile", key])),
                            )
                            .child(
                                div()
                                    .id(key)
                                    .max_h(rems(16.))
                                    .overflow_y_scroll()
                                    .p_3()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(c.border)
                                    .text_xs()
                                    .line_height(rems(1.25))
                                    .child(
                                        self.file[key]
                                            .as_str()
                                            .map(str::to_owned)
                                            .unwrap_or_else(|| label(&["reconcile", "missing"])),
                                    ),
                            )
                    })),
            );
        }
        let mut actions = v_flex()
            .gap_2()
            .border_t_1()
            .border_color(c.border)
            .pt_3()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["reconcile", "resolution"])),
            );
        for (action, caption) in [
            ("keep_current", "keepCurrent"),
            ("import_paused", "importPaused"),
        ] {
            actions = actions.child(
                Radio::new(action)
                    .label(label(&["reconcile", caption]))
                    .checked(self.action == action)
                    .disabled(
                        self.busy
                            || (action == "import_paused" && self.file["importAllowed"] != true),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.action = action;
                        cx.notify();
                    })),
            );
        }
        body.child(actions)
            .when(self.file["importAllowed"] != true, |v| {
                v.child(form::status(&label(&["reconcile", "dedicatedEdit"]), false, cx).text_xs())
            })
            .child(
                Button::new("apply-memory-conflict")
                    .primary()
                    .h_8()
                    .px_3()
                    .rounded(px(26.))
                    .text_sm()
                    .icon(IconName::Check)
                    .label(label(&["reconcile", "apply"]))
                    .disabled(
                        self.busy
                            || (self.action == "import_paused"
                                && self.file["importAllowed"] != true),
                    )
                    .on_click(cx.listener(|s, _, w, cx| s.apply(w, cx))),
            )
            .children(
                self.error
                    .as_ref()
                    .map(|e| form::status(e, true, cx).text_xs()),
            )
    }
}
