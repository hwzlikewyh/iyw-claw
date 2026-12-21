use super::*;
use gpui_kit::component::ActiveTheme;
use crate::{appearance::Colors, dialog_controls::Metrics};
use gpui_kit::{
    assets::IconName,
    base::{Button, DialogTitle},
    component::{h_flex, input::Input, v_flex, Icon},
    prelude::FluentBuilder,
};

const DESCRIPTION: &str =
    "为本条消息选择参考文件或文件夹，原助理会据此检索。历史消息中的引用仍可使用。";
const SCOPE_HINT: &str =
    "文件夹包含子目录。选择随本条消息发送，发送后清空输入框；不覆盖历史消息的引用范围。";

impl Picker {
    fn header(&self, m: &Metrics, c: Colors) -> Div {
        v_flex()
            .gap(m.dp(6.))
            .pr(m.dp(40.))
            .flex_shrink_0()
            .child(
                DialogTitle::new()
                    .text_size(m.dp(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(
                        h_flex()
                            .gap(m.dp(8.))
                            .child(Icon::from(IconName::BookOpen).size(m.dp(16.)))
                            .child("云端知识库"),
                    ),
            )
            .child(
                div()
                    .text_size(m.dp(14.))
                    .line_height(m.dp(20.))
                    .text_color(c.muted_fg)
                    .child(DESCRIPTION),
            )
    }

    fn toolbar(&self, m: &Metrics, c: Colors, cx: &Context<Self>) -> Div {
        let mut categories = h_flex()
            .p(m.dp(4.))
            .gap(m.dp(4.))
            .rounded(m.dp(6.))
            .bg(c.muted);
        for (category, label) in [(0, "知识库"), (1, "客户库")] {
            categories = categories.child(
                Button::new(("knowledge-category", category as usize))
                    .h(m.dp(32.))
                    .flex_1()
                    .rounded(m.dp(4.))
                    .text_sm()
                    .disabled(self.saving)
                    .accessibility_label(label)
                    .aria_toggled((self.category == category).into())
                    .hover(move |v| v.bg(c.background.opacity(0.7)))
                    .focus_visible(move |v| v.bg(c.background).text_color(c.primary_text()))
                    .child(label)
                    .when(self.category == category, |b| b.bg(c.background))
                    .on_click(cx.listener(move |s, _, w, cx| s.change_category(category, w, cx))),
            );
        }
        v_flex()
            .gap(m.dp(12.))
            .flex_shrink_0()
            .child(categories)
            .child(Input::new(&self.query).aria_label("按名称筛选文件夹").cleanable(true)
                .h_9().rounded_full().px_3().prefix(Icon::from(IconName::Search).size_4().text_color(c.muted_fg)))
    }

    pub(super) fn notice(&self, label: &str, retry: bool, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        v_flex()
            .p_4()
            .gap_2()
            .text_sm()
            .text_color(if retry { c.danger() } else { c.muted_fg })
            .child(label.to_owned())
            .when(retry, |s| {
                s.child(
                    Button::new("reload-knowledge")
                        .px_3()
                        .py_2()
                        .accessibility_label("重新加载")
                        .h_8().rounded_full().border_1().border_color(c.border)
                        .hover(move |v| v.bg(c.muted)).focus_visible(move |v| v.border_color(c.primary))
                        .child("重新加载")
                        .on_click(cx.listener(|s, _, _, cx| {
                            if s.selection.is_none() {
                                s.load_selection(cx);
                            } else {
                                s.load_folders(cx);
                            }
                        })),
                )
            })
            .into_any_element()
    }

    fn selected_panel(&self, narrow: bool, cx: &Context<Self>) -> AnyElement {
        let c = Colors::get(cx);
        let selected = self
            .selection
            .as_ref()
            .map_or(&[][..], |s| s.selected.as_slice());
        let title = format!("已选范围（{}）", selected.len());
        let mut items = v_flex()
            .id("knowledge-selected-items")
            .min_h_0()
            .overflow_y_scroll();
        for (index, item) in selected.iter().enumerate() {
            items = items.child(self.selected_row((index, item), cx));
        }
        v_flex()
            .gap_2()
            .p_3()
            .min_h_0()
            .flex_shrink_0()
            .rounded(px(6.))
            .bg(c.muted.opacity(0.3))
            .when(narrow, |s| s.max_h(px(128.)).w_full())
            .when(!narrow, |s| s.w(px(240.)).h_full())
            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(title))
            .when(selected.is_empty(), |s| {
                s.child(
                    div()
                        .text_xs()
                        .text_color(c.muted_fg)
                        .child("未限定范围，知识库工具保持原有默认检索行为。"),
                )
            })
            .child(items)
            .into_any_element()
    }

    fn selected_row(&self, (index, item): (usize, &Choice), cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let choice = item.clone();
        let category = if item.category == 0 {
            "知识库"
        } else {
            "客户库"
        };
        let detail = format!(
            "{category}{}",
            if item.kind == "folder" {
                " · 包含子目录"
            } else {
                ""
            }
        );
        h_flex()
            .min_h(px(40.))
            .gap_2()
            .child(
                Icon::from(if item.kind == "folder" {
                    IconName::Folder
                } else {
                    IconName::FileText
                })
                .size(px(16.))
                .flex_shrink_0(),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().truncate().child(item.name.clone()))
                    .child(div().text_xs().text_color(c.muted_fg).child(detail)),
            )
            .child(
                Button::new(("knowledge-remove", index))
                    .size(px(32.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .disabled(self.saving)
                    .rounded(px(6.))
                    .hover(move |b| b.bg(c.muted))
                    .accessibility_label(format!("移除 {}", item.name))
                    .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new("移除选择").build(w, cx))
                    .child(Icon::from(IconName::X).size(px(14.)))
                    .on_click(cx.listener(move |s, _, _, cx| s.toggle(&choice, cx))),
            )
    }

    fn footer(&self, narrow: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let empty = self
            .selection
            .as_ref()
            .is_none_or(|s| s.selected.is_empty());
        let actions = h_flex()
            .gap_3()
            .justify_end()
            .child(
                Button::new("knowledge-clear")
                    .px_3()
                    .h(px(32.))
                    .rounded(px(26.))
                    .disabled(self.saving || empty)
                    .styles(|s| s.disabled(|v| v.opacity(0.45)))
                    .accessibility_label("清空")
                    .child("清空")
                    .hover(move |b| b.bg(c.muted))
                    .on_click(cx.listener(|s, _, _, cx| s.clear(cx))),
            )
            .child(
                Button::new("knowledge-save")
                    .px_3()
                    .h(px(32.))
                    .rounded(px(26.))
                    .bg(c.primary)
                    .text_color(cx.theme().primary_foreground)
                    .disabled(self.saving || self.selection.is_none())
                    .accessibility_label("保存选择")
                    .hover(move |v| v.bg(c.primary.opacity(0.86)))
                    .styles(|s| s.disabled(|v| v.opacity(0.5)))
                    .child(if self.saving {
                        "正在保存…"
                    } else {
                        "保存选择"
                    })
                    .on_click(cx.listener(|s, _, w, cx| s.save(w, cx))),
            );
        h_flex()
            .gap_3()
            .flex_shrink_0()
            .when(narrow, |s| s.flex_col().items_stretch())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(SCOPE_HINT),
            )
            .child(actions)
    }
}

impl Render for Picker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let m = Metrics::new(self.scale.get(), cx);
        let c = Colors::get(cx);
        let narrow = w.viewport_size().width < px(640.);
        let mut body = v_flex()
            .relative()
            .w_full()
            .h((w.viewport_size().height - px(32.)).min(m.dp(672.)))
            .p(m.dp(16.))
            .gap(m.dp(12.))
            .min_h_0()
            .text_color(c.foreground)
            .font(crate::dialog_controls::font())
            .child(self.header(&m, c));
        if self.selection.is_some() {
            body = body.child(self.toolbar(&m, c, cx)).child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .gap_3()
                    .when(narrow, |s| s.flex_col())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .h_full()
                            .border_1()
                            .border_color(c.border)
                            .rounded(px(6.))
                            .overflow_hidden()
                            .child(self.tree(cx)),
                    )
                    .child(self.selected_panel(narrow, cx)),
            );
        } else {
            body = body.child(div().flex_1().child(self.notice(
                self.error.as_deref().unwrap_or("正在加载…"),
                !self.loading,
                cx,
            )));
        }
        if let Some(error) = self.error.as_ref().filter(|_| self.selection.is_some()) {
            body = body.child(div().text_sm().text_color(c.danger()).child(error.clone()));
        }
        body.child(self.footer(narrow, cx)).child(m.close())
    }
}
