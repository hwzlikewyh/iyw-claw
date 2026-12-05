use super::*;
use gpui_kit::{
    assets::IconName,
    base::Button as BaseButton,
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        menu::{DropdownMenu, PopupMenuItem},
        v_flex, Disableable, Icon,
    },
    prelude::FluentBuilder,
};

impl Correction {
    fn document_picker(&self, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let writable = DOCUMENTS.map(|(id, _)| self.writable(id));
        let selected = self.document;
        let label = DOCUMENTS.iter().find(|(id, _)| *id == selected).unwrap().1;
        Button::new("memory-document")
            .outline()
            .w_full()
            .justify_between()
            .label(label)
            .accessibility_label("文档")
            .dropdown_caret(true)
            .disabled(self.loading || self.saving || self.settings.is_null())
            .dropdown_menu(move |mut menu, _, _| {
                for (index, (id, label)) in DOCUMENTS.into_iter().enumerate() {
                    let owner = owner.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .checked(selected == id)
                            .disabled(!writable[index])
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |s, cx| {
                                    s.document = id;
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu
            })
    }

    fn field(&self, (name, state): (&'static str, &Entity<TextareaState>)) -> Div {
        v_flex().gap_2().child(text(name)).child(
            Textarea::new(state)
                .aria_label(name)
                .h(px(96.))
                .disabled(self.loading || self.saving)
                .rounded(px(8.)),
        )
    }

    fn header(&self, cx: &Context<Self>) -> Div {
        let colors = Colors::get(cx);
        v_flex()
            .gap_2()
            .pr_6()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text("更正用户记忆")),
            )
            .child(
                div()
                    .text_color(colors.muted_fg)
                    .child(text("通过宿主服务精确替换一条记忆记录。")),
            )
    }

    fn footer(&self, w: &Window, cx: &Context<Self>) -> Div {
        let footer = if f32::from(w.viewport_size().width) < 640. {
            v_flex().flex_col_reverse().items_stretch()
        } else {
            h_flex().justify_end()
        };
        footer
            .gap_2()
            .child(
                Button::new("cancel-memory-correction")
                    .outline()
                    .label("取消")
                    .accessibility_label("取消")
                    .disabled(self.saving)
                    .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
            )
            .child(
                Button::new("save-memory-correction")
                    .primary()
                    .label(if self.saving {
                        "保存中..."
                    } else {
                        "保存更正"
                    })
                    .accessibility_label("保存更正")
                    .loading(self.saving)
                    .disabled(!self.can_submit(cx))
                    .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
            )
    }

    fn error_notice(&self, cx: &Context<Self>) -> Div {
        let mut row = v_flex().gap_2();
        if let Some(error) = &self.error {
            row = row
                .child(
                    div()
                        .id("memory-correction-error")
                        .role(Role::Alert)
                        .p_3()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgb(0xef4444).opacity(0.3))
                        .bg(rgb(0xef4444).opacity(0.05))
                        .text_color(rgb(0xf87171))
                        .text_xs()
                        .child(text(error.clone())),
                )
                .child(
                    Button::new("reload-memory-settings")
                        .ghost()
                        .label("重新加载")
                        .accessibility_label("重新加载")
                        .disabled(self.loading || self.saving)
                        .on_click(cx.listener(|s, _, _, cx| s.load(cx))),
                );
        }
        row
    }
}

impl Render for Correction {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::get(cx);
        v_flex()
            .relative()
            .p_6()
            .gap_4()
            .text_sm()
            .text_color(colors.foreground)
            .child(self.header(cx))
            .child(
                BaseButton::new("close-memory-correction")
                    .absolute()
                    .top_4()
                    .right_4()
                    .accessibility_label("关闭")
                    .size(px(24.))
                    .rounded_full()
                    .disabled(self.saving)
                    .hover(move |s| s.bg(colors.muted))
                    .child(Icon::from(IconName::X).size(px(16.)))
                    .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
            )
            .child(
                div()
                    .id("memory-correction-fields")
                    .max_h(w.viewport_size().height - px(200.))
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .gap_4()
                            .child(
                                v_flex()
                                    .gap_2()
                                    .child(text("文档"))
                                    .child(self.document_picker(cx)),
                            )
                            .child(self.field(("现有内容", &self.old)))
                            .child(self.field(("更正后的内容", &self.new)))
                            .when(self.loading, |s| s.child(text("正在读取记忆文档…")))
                            .child(self.error_notice(cx)),
                    ),
            )
            .child(self.footer(w, cx))
    }
}
