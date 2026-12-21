use super::*;
impl Render for Entries {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toolbar = self.toolbar(cx);
        let mut body =
            v_flex().p_4().gap_3().child(toolbar).children(self.error.as_ref().map(|e| form::status(e, true, cx)));
        if self.loading {
            return body.child(form::status(&label(&["entries", "loading"]), false, cx).py_6());
        }
        if self.data.is_null() {
            return body;
        }
        let rows = self.data["entries"].as_array().map(Vec::as_slice).unwrap_or_default();
        if !rows.is_empty() {
            body = body.child(self.facets(cx));
        }
        let visible: Vec<_> = rows.iter().filter(|row| self.map.matches(row)).collect();
        let count = visible.len();
        if visible.is_empty() {
            body = body.child(
                form::status(
                    &label(&[
                        "entries",
                        if rows.is_empty() && self.query.read(cx).value().trim().is_empty() {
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
        } else if self.owner.upgrade().is_some_and(|o| o.read(cx).mode == documents::Mode::Map) {
            body = body.child(self.graph_view(&visible, cx));
        } else {
            body =
                body.children(visible.into_iter().enumerate().map(|(index, entry)| self.entry_row((index, entry), cx)));
        }
        body.child(self.pagination(count, cx))
    }
}
impl Entries {
    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let disabled = self.editing() || locked(&self.owner, cx);
        let c = Colors::get(cx);
        h_flex()
            .flex_wrap()
            .gap_3()
            .child(
                Input::new(&self.query)
                    .prefix(Icon::from(IconName::Search).size_4().text_color(c.muted_fg))
                    .cleanable(true)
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
                    .tooltip(label(&["entries", "refresh"]))
                    .accessibility_label(label(&["entries", "refresh"]))
                    .disabled(disabled || self.loading)
                    .on_click(cx.listener(|s, _, _, cx| s.load(cx))),
            )
    }
    fn pagination(&self, count: usize, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let disabled = self.editing() || locked(&self.owner, cx);
        let total = self.data["total"].as_u64().unwrap_or(0) as usize;
        h_flex()
            .justify_between()
            .gap_2()
            .border_t_1()
            .border_color(c.border)
            .pt_3()
            .text_xs()
            .text_color(c.muted_fg)
            .child(format!("{count} / {total} {}", label(&["entries", "count"])))
            .when(total > PAGE_SIZE, |v| {
                v.child(
                    h_flex()
                        .gap_1()
                        .child(
                            Button::new("memory-entry-previous")
                                .ghost()
                                .size_9()
                                .rounded(px(26.))
                                .icon(IconName::ChevronLeft)
                                .tooltip(label(&["entries", "previous"]))
                                .accessibility_label(label(&["entries", "previous"]))
                                .disabled(disabled || self.offset == 0)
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
                                .tooltip(label(&["entries", "next"]))
                                .accessibility_label(label(&["entries", "next"]))
                                .disabled(disabled || self.offset + PAGE_SIZE >= total)
                                .on_click(cx.listener(|s, _, _, cx| {
                                    s.offset += PAGE_SIZE;
                                    s.load(cx);
                                })),
                        ),
                )
            })
    }
}
