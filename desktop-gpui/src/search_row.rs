use super::*;
impl Search {
    pub(super) fn result_row(&self, i: usize, hit: &Hit, cx: &Context<Self>) -> Button {
        let c = Colors::get(cx);
        let row = Button::new(("search-result", i))
            .role(Role::ListBoxOption)
            .selected(i == self.selected)
            .accessibility_label(hit.label().to_owned())
            .tooltip({
                let title = hit.label().to_owned();
                move |w, cx| gpui_kit::component::tooltip::Tooltip::new(title.clone()).build(w, cx)
            })
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .py(px(12.))
            .rounded(px(10.))
            .when(i == self.selected, |b| b.bg(c.primary.opacity(0.09)))
            .hover(move |b| b.bg(c.muted))
            .active(move |b| b.bg(c.primary.opacity(0.12)))
            .focus_visible(move |b| b.bg(c.muted).text_color(c.primary_text()))
            .on_click(cx.listener(move |s, _, w, cx| s.choose(i, w, cx)));
        match hit {
            Hit::Chat(chat) => {
                let dot = match chat.status.as_str() {
                    "in_progress" => 0xfacc15,
                    "pending_review" => 0x3b82f6,
                    "completed" => 0x22c55e,
                    "cancelled" => 0xef4444,
                    _ => 0x9ca3af,
                };
                let agent = self
                    .agents
                    .iter()
                    .find(|(k, _)| k == &chat.agent_type)
                    .map(|(_, name)| name.clone())
                    .unwrap_or_else(|| crate::session_manager::builtin_name(&chat.agent_type)
                        .unwrap_or("其他智能体").to_owned());
                row.child(div().size(px(8.)).rounded_full().bg(rgb(dot)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(text(hit.label().to_owned())),
                    )
                    .child(div().text_xs().text_color(c.muted_fg).child(text(agent)))
            }
            Hit::Artifact(a) => {
                let icon = if a.kind == "directory" {
                    gpui_kit::assets::IconName::Folder
                } else if a.kind == "url" {
                    gpui_kit::assets::IconName::Link
                } else {
                    gpui_kit::assets::IconName::File
                };
                row.child(Icon::from(icon).size(px(16.)).text_color(c.muted_fg))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(text(a.display_name.clone())))
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(c.muted_fg)
                                    .child(text(a.path.clone())),
                            ),
                    )
                    .child(
                        div()
                            .max_w(px(128.))
                            .truncate()
                            .text_xs()
                            .text_color(c.muted_fg)
                            .child(text(
                                a.conversation_title
                                    .clone()
                                    .unwrap_or_else(|| "未命名会话".into()),
                            )),
                    )
            }
        }
    }
}
