use super::*;
impl Render for Entries {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let disabled = self.busy || locked(&self.owner, cx);
        let c = Colors::get(cx);
        let toolbar = h_flex()
            .flex_wrap()
            .gap_3()
            .child(
                Input::new(&self.query)
                    .bg(cx.theme().input.opacity(0.3))
                    .min_w(rems(10.))
                    .flex_1()
                    .h_9()
                    .rounded(px(26.))
                    .aria_label(label(&["entries", "search"]))
                    .disabled(disabled),
            )
            .child(
                Checkbox::new("memory-show-inactive")
                    .label(label(&["entries", "showInactive"]))
                    .checked(self.inactive)
                    .disabled(disabled)
                    .on_click(cx.listener(|s, value: &bool, _, cx| {
                        s.inactive = *value;
                        s.offset = 0;
                        s.load(cx);
                    })),
            )
            .child(
                Button::new("reload-memory-entries")
                    .ghost()
                    .size_9()
                    .rounded(px(26.))
                    .icon(IconName::RefreshCw)
                    .accessibility_label(label(&["entries", "refresh"]))
                    .disabled(self.busy || self.loading)
                    .on_click(cx.listener(|s, _, _, cx| s.load(cx))),
            );
        let mut body = v_flex()
            .p_4()
            .gap_3()
            .child(toolbar)
            .children(self.error.as_ref().map(|e| form::status(e, true, cx)));
        if self.loading {
            return body.child(form::status(&label(&["entries", "loading"]), false, cx).py_6());
        }
        if self.data.is_null() {
            return body;
        }
        let rows = self.data["entries"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if rows.is_empty() {
            body = body.child(
                form::status(
                    &label(&[
                        "entries",
                        if self.query.read(cx).value().is_empty() {
                            "empty"
                        } else {
                            "noMatches"
                        },
                    ]),
                    false,
                    cx,
                )
                .py_6(),
            );
        } else {
            body = body.children(
                rows.iter()
                    .enumerate()
                    .map(|(index, entry)| self.entry_row((index, entry), cx)),
            );
        }
        let total = self.data["total"].as_u64().unwrap_or(0) as usize;
        body.child(
            h_flex()
                .justify_between()
                .gap_2()
                .border_t_1()
                .border_color(c.border)
                .pt_3()
                .text_xs()
                .text_color(c.muted_fg)
                .child(format!("{total} {}", label(&["entries", "count"])))
                .child(
                    h_flex()
                        .gap_1()
                        .child(
                            Button::new("memory-entry-previous")
                                .ghost()
                                .size_9()
                                .rounded(px(26.))
                                .icon(IconName::ChevronLeft)
                                .accessibility_label(label(&["entries", "previous"]))
                                .disabled(self.busy || self.offset == 0)
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.offset = s.offset.saturating_sub(PAGE_SIZE);
                                    s.load(cx);
                                })),
                        )
                        .child(
                            Button::new("memory-entry-next")
                                .ghost()
                                .size_9()
                                .rounded(px(26.))
                                .icon(IconName::ChevronRight)
                                .accessibility_label(label(&["entries", "next"]))
                                .disabled(self.busy || self.offset + PAGE_SIZE >= total)
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.offset += PAGE_SIZE;
                                    s.load(cx);
                                })),
                        ),
                ),
        )
    }
}
