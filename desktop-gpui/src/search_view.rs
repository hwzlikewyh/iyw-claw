use super::*;
use gpui_kit::{
    base::Button,
    component::{h_flex, v_flex, Icon},
    prelude::FluentBuilder,
};

impl Search {
    fn tabs(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut row = h_flex().px(px(12.)).border_b_1().border_color(c.border);
        for (files, label) in [(false, "会话"), (true, "文件")] {
            row = row.child(
                Button::new(label)
                    .accessibility_label(label)
                    .selected(files == self.files)
                    .h(px(36.))
                    .px(px(12.))
                    .relative()
                    .flex()
                    .items_center()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if self.files == files {
                        c.foreground
                    } else {
                        c.muted_fg
                    })
                    .child(text(label))
                    .when(self.files == files, |b| {
                        b.child(
                            div()
                                .absolute()
                                .left(px(12.))
                                .right(px(12.))
                                .bottom_0()
                                .h(px(2.))
                                .rounded_full()
                                .bg(c.foreground),
                        )
                    })
                    .on_click(cx.listener(move |s, _, w, cx| s.set_tab(files, w, cx))),
            );
        }
        row
    }
    fn agents(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut row = h_flex()
            .flex_wrap()
            .gap(px(4.))
            .px(px(12.))
            .py(px(8.))
            .border_b_1()
            .border_color(c.border);
        for (i, (key, label)) in std::iter::once((None, "全部"))
            .chain(
                self.agents
                    .iter()
                    .map(|(id, name)| (Some(id.clone()), name.as_str())),
            )
            .enumerate()
        {
            row = row.child(
                Button::new(("search-agent", i))
                    .accessibility_label(label.to_owned())
                    .h(px(24.))
                    .px(px(8.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .text_xs()
                    .when(self.agent == key, |b| b.bg(c.muted))
                    .child(text(label.to_owned()))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.agent = key.clone();
                        s.reset(cx);
                    })),
            );
        }
        row
    }
    fn list(&self, w: &Window, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let mut children = Vec::new();
        if self.files {
            children.push(
                div()
                    .p_2()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(text("成果"))
                    .into_any_element(),
            );
        }
        let note = if self.loading.is_some() {
            Some("搜索中...")
        } else if self.error.is_some() || self.rows.incomplete {
            Some("搜索失败，请重试")
        } else if self.rows.rows.is_empty() {
            Some(if self.files {
                "没有匹配的成果"
            } else if self.input.read(cx).value().trim().is_empty() && self.agent.is_none() {
                "输入关键词搜索会话"
            } else {
                "未找到结果。"
            })
        } else {
            None
        };
        if let Some(note) = note {
            children.push(
                h_flex()
                    .justify_center()
                    .gap_2()
                    .py(px(24.))
                    .line_height(px(20.))
                    .text_color(
                        if !self.files
                            && self.loading.is_none()
                            && self.error.is_none()
                            && !self.rows.incomplete
                        {
                            c.foreground
                        } else {
                            c.muted_fg
                        },
                    )
                    .when(
                        self.loading.is_some() && w.is_visible() && !cx.reduce_motion(),
                        |row| row.child(gpui_kit::component::spinner::Spinner::new()),
                    )
                    .child(text(note))
                    .when(self.error.is_some() || self.rows.incomplete, |b| {
                        b.child(
                            Button::new("search-retry")
                                .accessibility_label("重试")
                                .child(
                                    Icon::from(gpui_kit::assets::IconName::RefreshCw).size(px(16.)),
                                )
                                .on_click(cx.listener(|s, _, _, cx| s.refresh(cx))),
                        )
                    })
                    .into_any_element(),
            );
        }
        children.extend(
            self.rows
                .rows
                .iter()
                .enumerate()
                .map(|(i, hit)| self.result_row(i, hit, cx).into_any_element()),
        );
        children.push(self.pages(cx).into_any_element());
        v_flex()
            .id("search-list")
            .h(px(384f32.min(f32::from(w.viewport_size().height) * 0.5)))
            .px(px(8.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .children(children)
    }
}
impl Render for Search {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let label = self
            .scope
            .as_ref()
            .map_or_else(|| "搜索".to_owned(), |f| format!("搜索 — {}", f.name));
        let placeholder = if self.files {
            "搜索文件、目录或成果..."
        } else {
            "搜索会话或历史消息..."
        };
        let header = h_flex()
            .h(px(41.))
            .px(px(16.))
            .gap_2()
            .border_b_1()
            .border_color(c.border)
            .child(
                Icon::default()
                    .data(include_bytes!("../assets/dialog/Folder.svg"))
                    .size(px(16.))
                    .text_color(c.muted_fg),
            )
            .child(
                div()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(label)),
            );
        v_flex()
            .relative()
            .text_sm()
            .font(crate::dialog_controls::font())
            .key_context("NativeSearch")
            .on_action(cx.listener(|s, _: &ToggleSearch, w, cx| {
                if let Some(modal) = &s.modal {
                    NativeDialog::dismiss(modal, w, cx);
                }
            }))
            .child(header)
            .child(self.tabs(cx))
            .child(
                h_flex()
                    .px(px(12.))
                    .gap(px(8.))
                    .h(px(49.))
                    .border_b_1()
                    .border_color(c.border)
                    .child(
                        Icon::from(gpui_kit::assets::IconName::Search)
                            .size(px(20.))
                            .text_color(c.muted_fg),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                                if !matches!(e.keystroke.key.as_str(), "up" | "down")
                                    || s.rows.rows.is_empty()
                                {
                                    return;
                                }
                                if s.input
                                    .update(cx, |f, cx| f.marked_text_range(w, cx).is_some())
                                {
                                    return;
                                }
                                let max = s.rows.rows.len() - 1;
                                s.selected = if e.keystroke.key == "up" {
                                    s.selected.saturating_sub(1)
                                } else {
                                    (s.selected + 1).min(max)
                                };
                                let prefix = usize::from(s.files)
                                    + usize::from(s.error.is_some() || s.rows.incomplete);
                                s.scroll.scroll_to_item(s.selected + prefix);
                                w.prevent_default();
                                cx.stop_propagation();
                                cx.notify();
                            }))
                            .child(Styled::h(
                                Input::new(&self.input)
                                    .aria_label(placeholder)
                                    .pl_0()
                                    .appearance(false)
                                    .bordered(false),
                                px(48.),
                            )),
                    ),
            )
            .when(!self.files && self.agents.len() > 1, |v| {
                v.child(self.agents(cx))
            })
            .child(self.list(w, cx))
            .child(
                crate::dialog_controls::Metrics(1.)
                    .close()
                    .top(px(6.))
                    .right(px(16.)),
            )
    }
}

#[path = "search_row.rs"]
mod result_row;

#[path = "search_pagination.rs"]
mod pagination;
