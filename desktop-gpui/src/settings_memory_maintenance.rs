use super::*;
#[path = "settings_memory_migration.rs"]
mod migration;
impl Panel {
    pub(super) fn maintenance_view(&self, _: &Window, cx: &Context<Self>) -> Div {
        let actions = h_flex()
            .gap_1()
            .child(
                Button::new("preview-memory-migration")
                    .ghost()
                    .size_9()
                    .rounded(px(26.))
                    .icon(IconName::ScanEye)
                    .accessibility_label(label(&["maintenance", "preview"]))
                    .tooltip(label(&["maintenance", "preview"]))
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| {
                        migration::Migration::open(s.api.clone(), s.owner.clone(), w, cx)
                    })),
            )
            .child(
                Button::new("run-memory-maintenance")
                    .ghost()
                    .size_9()
                    .rounded(px(26.))
                    .icon(IconName::RefreshCw)
                    .accessibility_label(label(&["maintenance", "run"]))
                    .tooltip(label(&["maintenance", "run"]))
                    .disabled(self.busy || self.data["busy"] == true)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.operate(("run_user_memory_maintenance", json!({})), false, cx)
                    })),
            );
        let mut body = section(cx).border_t_1().child(heading(
            &label(&["maintenance", "title"]),
            None,
            actions,
            cx,
        ));
        if self.data.is_null() {
            return body
                .child(form::status(&label(&["maintenance", "loading"]), false, cx).text_xs());
        }
        let last = self.data["modelReview"]["lastCompletedAt"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| label(&["maintenance", "never"]));
        body = body
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x_4()
                    .gap_y_1()
                    .text_xs()
                    .text_color(Colors::get(cx).muted_fg)
                    .child(format!(
                        "{}: {}",
                        label(&["maintenance", "active"]),
                        value(&self.data, "activeCount")
                    ))
                    .child(format!(
                        "{}: {}",
                        label(&["maintenance", "expired"]),
                        value(&self.data, "expiredCount")
                    ))
                    .child(format!("{}: {last}", label(&["maintenance", "lastReview"]))),
            )
            .when(self.data["modelReview"]["lastErrorCode"].is_string(), |v| {
                v.child(form::status(&label(&["maintenance", "reviewFailed"]), true, cx).text_xs())
            })
            .child(
                Checkbox::new("memory-maintenance-history")
                    .label(label(&["maintenance", "history"]))
                    .checked(self.history)
                    .on_click(cx.listener(|s, history: &bool, _, cx| {
                        s.history = *history;
                        cx.notify();
                    })),
            );
        let reviews: Vec<_> = self.data["modelReview"]["reviews"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| self.history || v["status"] == "pending")
            .collect();
        if reviews.is_empty() {
            return body
                .child(form::status(&label(&["maintenance", "empty"]), false, cx).text_xs());
        }
        body.child(
            div()
                .id("memory-maintenance-reviews")
                .max_h(rems(24.))
                .overflow_y_scroll()
                .child(
                    v_flex().children(
                        reviews
                            .into_iter()
                            .enumerate()
                            .map(|(index, review)| self.review_row((index, review), cx)),
                    ),
                ),
        )
    }
    fn review_row(&self, (index, review): (usize, &Value), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let pending = review["status"] == "pending";
        let stale = self.data["staleReviewIds"]
            .as_array()
            .is_some_and(|ids| ids.contains(&review["id"]));
        let id = review["id"].clone();
        let dismiss = id.clone();
        let status = if stale && pending {
            "stale"
        } else {
            review["status"].as_str().unwrap_or_default()
        };
        v_flex().gap_2().py_3().border_b_1().border_color(c.border).child(div().text_sm().line_height(rems(1.25)).child(value(review,"content")))
            .child(div().border_l_2().border_color(c.border).pl_3().text_xs().text_color(c.muted_fg).child(value(review,"quote")))
            .child(div().text_xs().child(value(review,"reason")))
            .child(h_flex().justify_between().gap_3().text_xs().child(label(&["maintenance",status]))
                .when(pending,|v|v.child(h_flex().gap_1()
                    .child(Button::new(("apply-memory-review",index)).ghost().size_9().rounded(px(26.)).icon(IconName::Check).accessibility_label(label(&["maintenance","apply"]))
                    .tooltip(label(&["maintenance","apply"]))
                        .disabled(self.busy || stale).on_click(cx.listener(move|s,_,_,cx|s.operate(("resolve_user_memory_review",json!({"request":{"id":id,"expectedRevision":s.data["revision"],"apply":true}})),true,cx))))
                    .child(Button::new(("dismiss-memory-review",index)).ghost().size_9().rounded(px(26.)).icon(IconName::X).accessibility_label(label(&["maintenance","dismiss"]))
                    .tooltip(label(&["maintenance","dismiss"]))
                        .disabled(self.busy).on_click(cx.listener(move|s,_,_,cx|s.operate(("resolve_user_memory_review",json!({"request":{"id":dismiss,"expectedRevision":s.data["revision"],"apply":false}})),true,cx)))))))
    }
}
