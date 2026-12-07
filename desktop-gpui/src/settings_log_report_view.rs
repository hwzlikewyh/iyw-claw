use super::*;
use gpui_kit::component::WindowExt;

struct ReportBody {
    owner: WeakEntity<Report>,
}
impl Render for ReportBody {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.owner
            .update(cx, |s, cx| s.dialog_content(w, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}
impl Report {
    fn open(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.opened {
            return;
        }
        self.result = Value::Null;
        self.load(w, cx);
        let owner = cx.weak_entity();
        let source = cx.entity();
        let body = cx.new(|cx| {
            cx.observe(&source, |_, _, cx| cx.notify()).detach();
            ReportBody {
                owner: owner.clone(),
            }
        });
        w.open_dialog(cx, move |dialog, w, cx| {
            let dialog = dialog.entrance(crate::motion::FORM_ENTRANCE);
            let busy = owner.upgrade().is_some_and(|s| s.read(cx).busy);
            let close = owner.clone();
            dialog
                .title(label(&["LogReport", "title"]))
                .w(w.rem_size() * 36.)
                .rounded(rems(0.625))
                .close_button(!busy)
                .overlay_closable(!busy)
                .keyboard(!busy)
                .child(body.clone())
                .on_close(move |_, _, cx| {
                    let _ = close.update(cx, |s, cx| {
                        s.opened = false;
                        cx.notify();
                    });
                })
        });
    }
    fn dialog_content(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        let mut body = v_flex().gap_5();
        let owner = cx.weak_entity();
        if self.result.is_null() {
            let count = self.description.read(cx).value().chars().count();
            body = body
                .child(
                    v_flex()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .line_height(rems(1.25))
                                .font_weight(FontWeight::MEDIUM)
                                .child(label(&["LogReport", "description"])),
                        )
                        .child(
                            Textarea::new(&self.description).bg(cx.theme().input.opacity(0.3))
                                .aria_label(label(&["LogReport", "description"]))
                                .h(rems(7.))
                                .rounded(rems(0.875))
                                .disabled(self.busy)
                                .on_paste(move |item, _, cx| {
                                    owner
                                        .update(cx, |s, cx| s.paste_images(item, cx))
                                        .unwrap_or(false)
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .line_height(rems(1.))
                                .text_color(c.muted_fg)
                                .text_right()
                                .child(format!("{count}/{MAX_DESCRIPTION}")),
                        ),
                )
                .child(self.date_field(cx))
                .child(self.screenshots(cx));
        } else {
            body = body.child(self.success_view(cx));
        }
        if let Some(error) = &self.error {
            body = body.child(form::status(error, true, cx));
        }
        let has_result = !self.result.is_null();
        let actions = h_flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("close-report-dialog")
                    .outline()
                    .h_9()
                    .px_3()
                    .text_sm()
                    .line_height(rems(1.25))
                    .rounded(px(26.))
                    .label(label(&[
                        "LogReport",
                        if has_result { "close" } else { "cancel" },
                    ]))
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| {
                        s.opened = false;
                        w.close_dialog(cx);
                        cx.notify();
                    })),
            )
            .when(!has_result, |v| {
                v.child(
                    Button::new("submit-native-log-report")
                        .primary()
                        .h_9()
                        .px_3()
                        .text_sm()
                        .line_height(rems(1.25))
                        .rounded(px(26.))
                        .icon(IconName::Upload)
                        .label(label(&[
                            "LogReport",
                            if self.busy { "submitting" } else { "submit" },
                        ]))
                        .disabled(
                            self.busy
                                || self.context.is_null()
                                || self.description.read(cx).value().trim().is_empty(),
                        )
                        .on_click(cx.listener(|s, _, _, cx| s.submit(cx))),
                )
            });
        body.child(actions).into_any_element()
    }
}
impl Render for Report {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .flex_wrap()
            .justify_between()
            .gap_3()
            .border_b_1()
            .border_color(Colors::get(cx).border)
            .py_4()
            .child(
                div()
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label(&["LogReport", "sectionTitle"])),
            )
            .child(
                Button::new("open-log-report")
                    .outline()
                    .h_8()
                    .px_3()
                    .text_sm()
                    .line_height(rems(1.25))
                    .rounded(px(26.))
                    .icon(IconName::Upload)
                    .label(label(&["LogReport", "title"]))
                    .on_click(cx.listener(|s, _, w, cx| s.open(w, cx))),
            )
    }
}
