use super::*;
impl Wizard {
    pub(super) fn secret_field(
        &self,
        key: &'static str,
        value: &str,
        caption: &str,
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let visible = self.visible.contains(key);
        let copy = value.to_owned();
        let copied = self.copied == Some(key);
        v_flex()
            .min_w_0()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .child(caption.to_owned()),
            )
            .child(
                h_flex()
                    .min_w_0()
                    .gap_1()
                    .p_1()
                    .pl_3()
                    .rounded_md()
                    .border_1()
                    .border_color(c.border)
                    .bg(c.muted.opacity(0.3))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .truncate()
                            .text_xs()
                            .font_family(cx.theme().mono_font_family.clone())
                            .child(if visible {
                                value.to_owned()
                            } else {
                                "•".repeat(value.len().min(32))
                            }),
                    )
                    .child(
                        Button::new(SharedString::from(format!("regenerate-{key}")))
                            .ghost()
                            .size_8()
                            .rounded(px(26.))
                            .icon(IconName::RefreshCw)
                            .accessibility_label(label(&["market", "regenerate"]))
                            .tooltip(label(&["market", "regenerate"]))
                            .on_click(cx.listener(|s, _, w, cx| s.regenerate(w, cx))),
                    )
                    .child(
                        Button::new(SharedString::from(format!("show-{key}")))
                            .ghost()
                            .size_8()
                            .rounded(px(26.))
                            .icon(if visible {
                                IconName::EyeOff
                            } else {
                                IconName::Eye
                            })
                            .tooltip(label(&["market", if visible { "hide" } else { "show" }]))
                            .toggled(visible)
                            .accessibility_label(label(&[
                                "market",
                                if visible { "hide" } else { "show" },
                            ]))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if !s.visible.remove(key) {
                                    s.visible.insert(key);
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("copy-{key}")))
                            .ghost()
                            .size_8()
                            .rounded(px(26.))
                            .icon(if copied {
                                IconName::Check
                            } else {
                                IconName::Copy
                            })
                            .accessibility_label(label(&["market", "copy"]))
                            .tooltip(label(&["market", "copy"]))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                                s.copied = Some(key);
                                cx.spawn(async move |view, cx| {
                                    cx.background_executor()
                                        .timer(Duration::from_millis(1500))
                                        .await;
                                    let _ = view.update(cx, |s, cx| {
                                        if s.copied == Some(key) {
                                            s.copied = None;
                                            cx.notify();
                                        }
                                    });
                                })
                                .detach();
                                cx.notify();
                            })),
                    ),
            )
    }
}
