use super::*;
impl Memory {
    pub(super) fn documents_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let dirty = self.dirty(cx);
        let head = v_flex()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(c.border)
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        Icon::from(IconName::FileText)
                            .size_4()
                            .mt_0p5()
                            .text_color(c.muted_fg),
                    )
                    .child(
                        v_flex()
                            .child(
                                div()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(label(&["manual", "title"])),
                            )
                            .child(
                                form::status(&label(&["manual", "description"]), false, cx)
                                    .mt_0p5()
                                    .text_xs()
                                    .line_height(rems(1.25)),
                            ),
                    ),
            )
            .child(self.document_tabs(cx).mt_3());
        let api = self.api.clone();
        let owner = cx.weak_entity();
        let clear = Button::new("clear-user-memory")
            .ghost()
            .h_8()
            .px_3()
            .text_sm()
            .rounded(px(26.))
            .icon(IconName::Trash)
            .label(label(&["clear", "trigger"]))
            .disabled(self.saving || dirty)
            .on_click(move |_, w, cx| {
                entries::deletion::Deletion::open(api.clone(), owner.clone(), None, w, cx)
            });
        let actions = h_flex()
            .flex_wrap()
            .gap_1()
            .px_4()
            .py_1()
            .border_b_1()
            .border_color(c.border)
            .child(div().flex_1().child(clear))
            .child(
                Button::new("memory-entries-mode")
                    .size_9()
                    .rounded(px(26.))
                    .icon(IconName::List)
                    .accessibility_label(label(&["entries", "listView"]))
                    .when(!self.source_view, |b| b.secondary())
                    .when(self.source_view, |b| b.ghost())
                    .disabled(self.saving || dirty)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.source_view = false;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("memory-source-mode")
                    .size_9()
                    .rounded(px(26.))
                    .icon(IconName::Code)
                    .accessibility_label(label(&["entries", "sourceView"]))
                    .when(self.source_view, |b| b.secondary())
                    .when(!self.source_view, |b| b.ghost())
                    .disabled(self.saving)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.source_view = true;
                        cx.notify();
                    })),
            );
        v_flex()
            .rounded_md()
            .border_1()
            .border_color(c.border)
            .bg(c.panel)
            .overflow_hidden()
            .child(head)
            .child(actions)
            .when(self.source_view, |v| v.child(self.source_editor(cx)))
            .when(!self.source_view, |v| v.children(self.entries.clone()))
    }
    fn document_tabs(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut tabs = h_flex()
            .w_full()
            .h_9()
            .p(px(3.))
            .rounded(px(26.))
            .bg(c.muted);
        for (index, key) in DOCUMENTS.into_iter().enumerate() {
            let active = index == self.active_document;
            tabs = tabs.child(
                gpui_kit::base::Button::new(key)
                    .accessibility_label(label(&["documents", key, "label"]))
                    .role(Role::Tab)
                    .selected(active)
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_1()
                    .h_full()
                    .px_2()
                    .rounded(rems(0.875))
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.foreground.opacity(if active { 1. } else { 0.6 }))
                    .when(active, |b| b.bg(c.background))
                    .child(label(&["documents", key, "label"]))
                    .on_click(cx.listener(move |s, _, w, cx| {
                        if s.active_document != index {
                            s.active_document = index;
                            s.create_entries(w, cx);
                            cx.notify();
                        }
                    })),
            );
        }
        tabs
    }
    fn source_editor(&self, cx: &Context<Self>) -> Div {
        let key = DOCUMENTS[self.active_document];
        let saved = &self.snapshot["documents"][key];
        let input = &self.documents[self.active_document];
        let content = input.read(cx).value();
        let marked = has_markers(saved["content"].as_str().unwrap_or_default());
        let readonly = saved["readonly"] == true;
        let lines = if content.is_empty() {
            0
        } else {
            1 + content.matches('\n').count()
                + content
                    .as_bytes()
                    .iter()
                    .enumerate()
                    .filter(|(i, b)| **b == b'\r' && content.as_bytes().get(i + 1) != Some(&b'\n'))
                    .count()
        };
        let stats = label(&["stats"])
            .replace("{chars}", &content.encode_utf16().count().to_string())
            .replace("{lines}", &lines.to_string());
        let c = Colors::get(cx);
        let statuses = h_flex()
            .flex_wrap()
            .gap_3()
            .when(self.dirty(cx), |v| {
                v.child(div().text_color(rgb(0xf59e0b)).child(label(&["dirty"])))
            })
            .when(readonly, |v| {
                v.child(div().text_color(rgb(0xf87171)).child(label(&["readonly"])))
            })
            .when(marked, |v| {
                v.child(
                    div()
                        .text_color(rgb(0xf59e0b))
                        .child(label(&["markerProtected"])),
                )
            })
            .child(stats);
        let meta = h_flex()
            .flex_wrap()
            .justify_between()
            .gap_2()
            .text_xs()
            .line_height(rems(1.))
            .text_color(c.muted_fg)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(saved["path"].as_str().unwrap_or_default().to_owned()),
            )
            .child(statuses);
        v_flex()
            .p_4()
            .gap_3()
            .child(meta)
            .when(marked, |v| {
                v.child(
                    div()
                        .rounded_md()
                        .border_1()
                        .border_color(Hsla::from(rgb(0xf59e0b)).opacity(0.3))
                        .bg(Hsla::from(rgb(0xf59e0b)).opacity(0.05))
                        .px_3()
                        .py_2()
                        .child(
                            form::status(&label(&["markerProtectedHint"]), false, cx)
                                .text_xs()
                                .text_color(rgb(0xf59e0b)),
                        ),
                )
            })
            .child(
                Textarea::new(input)
                    .bg(cx.theme().input.opacity(0.3))
                    .min_h(rems(18.))
                    .text_sm()
                    .line_height(rems(1.5))
                    .rounded(rems(0.875))
                    .font_family(cx.theme().mono_font_family.clone())
                    .aria_label(label(&["documents", key, "label"]))
                    .disabled(readonly || marked || self.saving),
            )
    }
}
fn has_markers(source: &str) -> bool {
    source.split("<!--").skip(1).any(|part| {
        part.trim_start()
            .strip_prefix("iyw-memory-")
            .is_some_and(|id| {
                id.strip_prefix("fallback-")
                    .unwrap_or(id)
                    .bytes()
                    .next()
                    .is_some_and(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            })
    })
}
