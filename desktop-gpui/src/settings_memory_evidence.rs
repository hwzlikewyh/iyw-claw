use super::*;

impl History {
    fn summary(&self, cx: &Context<Self>) -> Div {
        let sources = self
            .history
            .iter()
            .flat_map(|v| v["sources"].as_array().into_iter().flatten())
            .filter(|v| v["availability"] == "available")
            .filter_map(|v| v["conversation"]["id"].as_i64())
            .collect::<std::collections::HashSet<_>>();
        let used = self.receipts.iter().filter(|r| r["feedback"] == "used").count();
        let groups = [
            ("来源", sources.len()),
            ("版本", self.history.len()),
            ("使用记录", self.receipts.len()),
            ("有帮助", used),
        ];
        let mut row = h_flex().flex_wrap().gap_2();
        for (i, (title, count)) in groups.into_iter().enumerate() {
            let target = usize::from(i >= 2);
            row = row.child(
                Button::new(("evidence-section", i))
                    .ghost()
                    .h_8()
                    .label(format!("{title} {count}"))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.scroll.scroll_to_top_of_item(target);
                        cx.notify();
                    })),
            );
        }
        row
    }
    fn sections(&self, w: &Window, cx: &Context<Self>) -> impl IntoElement {
        let revisions = v_flex()
            .gap_2()
            .when(self.history.is_empty(), |v| {
                v.child(form::status(&label(&["authority", "noHistory"]), false, cx))
            })
            .children(self.history.iter().enumerate().map(|entry| self.revision(entry, cx)));
        let usage = v_flex()
            .gap_2()
            .py_3()
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label(&["authority", "receipts"])))
            .when(self.receipts.is_empty(), |v| {
                v.child(form::status(&label(&["authority", "noReceipts"]), false, cx))
            })
            .children(self.receipts.iter().enumerate().map(|entry| self.receipt(entry, cx)));
        v_flex()
            .id("memory-history-scroll")
            .track_scroll(&self.scroll)
            .max_h((w.viewport_size().height * 0.85 - px(210.)).max(px(140.)))
            .overflow_y_scroll()
            .child(revisions.flex_shrink_0())
            .child(usage.flex_shrink_0())
    }
}

impl Render for History {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = v_flex().min_w_0().gap_2().child(
            div()
                .w_full()
                .truncate()
                .text_sm()
                .text_color(Colors::get(cx).muted_fg)
                .child(self.content.clone()),
        );
        if self.loading {
            return body.child(form::status(&label(&["authority", "loading"]), false, cx));
        }
        if let Some(error) = &self.error {
            return body.child(form::status(error, true, cx)).child(
                Button::new("evidence-retry")
                    .outline()
                    .label("重试")
                    .on_click(cx.listener(|s, _, _, cx| s.load(cx))),
            );
        }
        body.child(self.summary(cx)).child(self.sections(w, cx))
    }
}
