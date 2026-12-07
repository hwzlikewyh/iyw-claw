use super::*;
impl Panel {
    pub(super) fn learning_view(&self, cx: &Context<Self>) -> Div {
        let enabled = self.data["config"]["enabled"] == true;
        let review = self.data["config"]["reviewEnabled"] == true;
        let available = self.data["available"] == true
            && self.data["models"]
                .as_array()
                .is_some_and(|v| !v.is_empty());
        let toggle = Switch::new("memory-learning-enabled")
            .checked(enabled)
            .accessibility_label(label(&["learning", "title"]))
            .disabled(self.busy || self.data.is_null() || (!enabled && !available))
            .on_click(cx.listener(|s, enabled, _, cx| {
                let mut config = s.data["config"].clone();
                config["enabled"] = json!(enabled);
                s.operate(
                    ("set_user_memory_learning", json!({"config":config})),
                    false,
                    cx,
                );
            }));
        let mut body = section(cx).border_t_1().child(
            h_flex()
                .justify_between()
                .gap_4()
                .child(
                    v_flex()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .line_height(rems(1.25))
                                .font_weight(FontWeight::MEDIUM)
                                .child(label(&["learning", "title"])),
                        )
                        .child(
                            form::status(&label(&["learning", "dataUse"]), false, cx)
                                .mt_1()
                                .text_xs()
                                .line_height(rems(1.)),
                        ),
                )
                .child(toggle),
        );
        if !self.data.is_null() {
            body = body
                .child(
                    h_flex().justify_end().child(
                        Button::new("refresh-memory-views")
                            .outline()
                            .min_h(rems(2.25))
                            .px_3()
                            .rounded(px(26.))
                            .text_sm()
                            .icon(IconName::RefreshCw)
                            .label(label(&["learning", "refresh"]))
                            .disabled(self.busy || !available || !enabled)
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.operate(("refresh_user_memory_views", json!({})), true, cx)
                            })),
                    ),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .gap_4()
                        .child(
                            div()
                                .text_sm()
                                .line_height(rems(1.25))
                                .child(label(&["maintenance", "enableReview"])),
                        )
                        .child(
                            Switch::new("memory-review-enabled")
                                .checked(review)
                                .accessibility_label(label(&["maintenance", "enableReview"]))
                                .disabled(self.busy || (!enabled && !review))
                                .on_click(cx.listener(|s, review, _, cx| {
                                    let mut config = s.data["config"].clone();
                                    config["reviewEnabled"] = json!(review);
                                    s.operate(
                                        ("set_user_memory_learning", json!({"config":config})),
                                        false,
                                        cx,
                                    );
                                })),
                        ),
                );
        }
        body
    }
}
