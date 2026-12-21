use crate::{
    appearance::Colors,
    knowledge_data::{Selection, TOKEN_PREFIX},
    workspace::Workspace,
};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{h_flex, tooltip::Tooltip, Icon},
    *,
};

impl Workspace {
    pub(crate) fn set_knowledge_selection(
        &mut self,
        selection: Selection,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let existing = self
            .draft
            .read(cx)
            .tokens()
            .iter()
            .find(|span| span.token().id().starts_with(TOKEN_PREFIX))
            .map(|span| span.range());
        let token = (!selection.selected.is_empty())
            .then(|| selection.token())
            .transpose()?;
        self.draft.update(cx, |input, cx| {
            if let Some(token) = token {
                input
                    .replace_range_with_token(existing.unwrap_or(0..0), token, w, cx)
                    .map_err(|e| e.to_string())?;
            } else if let Some(range) = existing {
                input.set_selected_range(range, cx);
                input.replace("", w, cx);
            }
            Ok::<(), String>(())
        })?;
        cx.notify();
        Ok(())
    }

    pub(crate) fn knowledge_chip(&self, id: String, label: String, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let detail = knowledge_detail(&id, &label);
        let tooltip = detail.clone();
        h_flex()
            .gap_1()
            .min_w_0()
            .max_w_full()
            .child(
                Button::new("edit-knowledge-selection")
                    .min_h(rems(1.75))
                    .min_w_0()
                    .max_w_full()
                    .flex()
                    .items_center()
                    .gap(rems(0.375))
                    .px_2()
                    .py_1()
                    .rounded(rems(0.375))
                    .border_1()
                    .border_color(c.border.opacity(0.7))
                    .bg(c.muted.opacity(0.45))
                    .text_color(c.foreground.opacity(0.9))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .accessibility_label(format!("编辑本条消息的知识库引用：{detail}"))
                    .hover(move |b| b.bg(c.muted))
                    .child(Icon::from(IconName::BookOpen).size(rems(0.875)))
                    .child(div().max_w(rems(7.)).truncate().child(label))
                    .tooltip(move |w, cx| Tooltip::new(tooltip.clone()).build(w, cx))
                    .on_click(cx.listener(|s, _, w, cx| s.open_knowledge(w, cx))),
            )
            .child(
                Button::new("remove-knowledge-selection")
                    .size(rems(1.75))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(rems(0.375))
                    .accessibility_label(format!("移除本条消息的知识库引用：{detail}"))
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new("移除知识库引用").build(w, cx))
                    .hover(move |b| b.bg(c.muted))
                    .child(Icon::from(IconName::X).size(rems(0.875)))
                    .on_click(cx.listener(move |s, _, w, cx| s.remove_composer_source(&id, w, cx))),
            )
    }
}

fn knowledge_detail(id: &str, label: &str) -> String {
    serde_json::from_str::<Selection>(id.trim_start_matches(TOKEN_PREFIX))
        .map(|s| {
            s.selected
                .into_iter()
                .map(|c| c.name)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_else(|_| label.to_owned())
}
