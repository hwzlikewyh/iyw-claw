use super::*;
use gpui_kit::{
    base::Button,
    component::{h_flex, v_flex, Icon},
    prelude::FluentBuilder,
};

impl Search {
    fn tabs(&self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::base::motion::{transition, Easing, Transition};
        const TAB_WIDTH: f32 = 3.25;
        const INSET: f32 = 0.75;
        const SLIDE: Duration = Duration::from_millis(150);
        let c = Colors::get(cx);
        let duration = if w.is_visible() { SLIDE } else { Duration::ZERO };
        let curve = Transition::new(duration).ease(|t| Easing::EaseOut.sample(t));
        let position = transition("search-underline", if self.files { TAB_WIDTH } else { 0. }, curve, w, cx);
        let mut row = h_flex().id("search-tabs").role(Role::TabList).aria_label("搜索类型")
            .relative().px_3().border_b_1().border_color(c.border).flex_shrink_0();
        for (files, label) in [(false, "会话"), (true, "文件")] {
            let active = self.files == files;
            let tab = Button::new(label).role(Role::Tab).accessibility_label(label)
                .selected(active).h_9().w(rems(TAB_WIDTH)).rounded_md()
                .text_sm().font_weight(FontWeight::MEDIUM)
                .text_color(if active { c.foreground } else { c.muted_fg })
                .focus_visible(move |s| s.text_color(c.primary_text()).bg(c.muted))
                .active(move |s| s.bg(c.primary.opacity(0.1)))
                .child(text(label))
                .on_click(cx.listener(move |s, _, w, cx| s.set_tab(files, w, cx)));
            row = row.child(crate::control_motion::tint(tab, c.panel, c.muted));
        }
        row.child(div().absolute().left(rems(INSET * 2. + position)).bottom_0()
            .h(px(2.)).w(rems(TAB_WIDTH - INSET * 2.)).rounded_full().bg(c.foreground))
    }

    fn agents(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let mut row = h_flex().id("search-agents").role(Role::Group).aria_label("按智能体筛选")
            .flex_wrap().gap_1().px_3().py_2().border_b_1().border_color(c.border);
        let agents = self.agents.iter().map(|(id, name)| (Some(id.clone()), name.as_str()));
        for (i, (key, label)) in std::iter::once((None, "全部")).chain(agents).enumerate() {
            let active = self.agent == key;
            let image = key.as_deref().and_then(crate::agent_glyph::image);
            let option = Button::new(("search-agent", i))
                .accessibility_label(label.to_owned()).aria_toggled(active.into())
                .h_6().px_2().rounded_md().gap_1p5().text_xs().flex_shrink_0()
                .text_color(if active { c.primary_text() } else { c.muted_fg })
                .focus_visible(move |v| v.text_color(c.primary_text()).bg(c.muted))
                .active(move |v| v.bg(c.primary.opacity(0.14)))
                .children(image.map(|pic| img(pic).size_3p5().flex_shrink_0()))
                .child(text(label.to_owned()))
                .on_click(cx.listener(move |s, _, _, cx| {
                    if s.agent != key {
                        s.agent = key.clone();
                        s.reset(cx);
                    }
                }));
            let rest = if active { c.panel.blend(c.primary.opacity(0.09)) } else { c.panel };
            row = row.child(crate::control_motion::tint(option, rest, c.muted));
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
                            c.button("search-retry", "重试", Icon::from(gpui_kit::assets::IconName::RefreshCw).size_4())
                                .size_8().rounded_full()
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
            .id("search-list").role(Role::ListBox).aria_label("搜索结果")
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
            .min_h(px(44.)).flex_shrink_0()
            .pl_4().pr_12()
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
            .child(self.tabs(w, cx))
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
                                    .cleanable(true)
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
                crate::dialog_controls::Metrics::new(1., cx)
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
