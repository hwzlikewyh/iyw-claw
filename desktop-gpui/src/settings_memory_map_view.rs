use super::*;
use gpui_kit::base::{Button as NodeButton, ScrollableMask, Scrollbar, ScrollbarMode};

const WIDE_VIEW: f32 = 1024.;
const LINK_WIDTH: f32 = 0.05;
const LIST_HEIGHT: f32 = 20.;
const STACK_HEIGHT: f32 = 9.;

impl Entries {
    pub(super) fn graph_view(&self, rows: &[&Value], w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let wide = w.viewport_size().width >= px(WIDE_VIEW);
        let graph = div()
            .flex()
            .w_full()
            .min_w_0()
            .rounded_lg()
            .border_1()
            .border_color(c.border)
            .bg(c.muted.opacity(0.2))
            .when(wide, |v| v.flex_row().items_center().p_5())
            .when(!wide, |v| v.flex_col().items_center().p_3())
            .child(column(self.choices(rows, wide, cx), wide))
            .child(connector(c, wide))
            .child(column(self.focus_card(cx), wide))
            .child(connector(c, wide))
            .child(column(self.connections(cx), wide));
        v_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .child(self.graph_hint(c, cx))
            .child(
                graph
                    .id("memory-graph")
                    .role(Role::Region)
                    .aria_label(label(&["map", "title"])),
            )
            .child(note(&label(&["map", "bot"]), c))
    }

    fn graph_hint(&self, c: Colors, cx: &Context<Self>) -> Div {
        h_flex()
            .min_w_0()
            .w_full()
            .min_h_8()
            .flex_wrap()
            .justify_between()
            .gap_2()
            .child(note(&label(&["map", "hint"]), c))
            .when(!self.map.trail.is_empty(), |v| {
                v.child(
                    Button::new("graph-back")
                        .ghost()
                        .rounded_full()
                        .h_8()
                        .icon(IconName::ArrowLeft)
                        .label(label(&["map", "back"]))
                        .accessibility_label(label(&["map", "back"]))
                        .on_click(cx.listener(|s, _, _, cx| s.back(cx))),
                )
            })
    }

    fn choices(&self, rows: &[&Value], wide: bool, cx: &Context<Self>) -> Div {
        let handle = &self.map.choices_scroll;
        let items = v_flex()
            .id("memory-choices")
            .w_full()
            .min_w_0()
            .gap_1()
            .pr_1()
            .max_h(rems(if wide { LIST_HEIGHT } else { STACK_HEIGHT }))
            .track_scroll(handle)
            .overflow_hidden()
            .children(
                rows.iter()
                    .enumerate()
                    .map(|(index, row)| self.choice((index, row), cx)),
            );
        bounded_scroll("memory-choices-scroll", items, handle)
    }

    fn choice(&self, (index, entry): (usize, &Value), cx: &Context<Self>) -> NodeButton {
        let c = Colors::get(cx);
        let id = entry["id"].as_str().unwrap_or_default().to_owned();
        let active = self.map.selected.as_ref().is_some_and(|n| {
            n["id"] == id && n["document"].as_str().unwrap_or(self.document) == self.document
        });
        let content = entry["content"].as_str().unwrap_or_default().to_owned();
        NodeButton::new(("memory-choice", index))
            .accessibility_label(content.clone())
            .selected(active)
            .aria_toggled(active.into())
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .gap_2()
            .rounded_md()
            .p_2()
            .border_1()
            .border_color(transparent_black())
            .text_sm()
            .line_height(rems(1.25))
            .hover(move |s| s.bg(c.muted))
            .when(active, |v| {
                v.border_color(c.primary.opacity(0.3))
                    .bg(c.background)
                    .text_color(c.primary_text())
            })
            .focus_visible(move |v| v.border_color(c.primary))
            .child(selection_marker(active, c))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .line_clamp(2)
                    .overflow_hidden()
                    .child(content),
            )
            .on_click(cx.listener(move |s, _, _, cx| {
                s.select_row(&id, cx);
            }))
    }

    fn select_row(&mut self, id: &str, cx: &mut Context<Self>) {
        let current = self.data["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|e| e["id"] == id)
            .cloned();
        if let Some(entry) = current {
            self.select_entry(entry, cx);
        }
    }
}

pub(super) fn note(text: &str, c: Colors) -> Div {
    div()
        .min_w_0()
        .text_xs()
        .line_height(rems(1.))
        .text_color(c.muted_fg)
        .child(text.to_owned())
}

fn connector(c: Colors, wide: bool) -> Div {
    div()
        .flex_shrink_0()
        .bg(c.primary.opacity(0.4))
        .when(wide, |v| v.w(relative(LINK_WIDTH)).h(px(1.)))
        .when(!wide, |v| v.w(px(1.)).h_6())
}

fn column(view: Div, wide: bool) -> Div {
    div()
        .min_w_0()
        .when(wide, |v| v.w_0().flex_1())
        .when(!wide, |v| v.w_full().flex_shrink_0())
        .child(view.w_full())
}

// 列内滚轮只推进当前列表。到达边界时交还给设置页，避免用户被困在内层滚动区。
pub(super) fn bounded_scroll(id: &'static str, body: impl IntoElement, handle: &ScrollHandle) -> Div {
    div()
        .relative()
        .w_full()
        .min_w_0()
        .child(body)
        .child(ScrollableMask::new(Axis::Vertical, handle).id(id))
        .child(Scrollbar::vertical(handle).mode(ScrollbarMode::Hover))
}

fn selection_marker(active: bool, c: Colors) -> Div {
    div()
        .size_2()
        .flex_shrink_0()
        .rounded_full()
        .when(active, |v| v.bg(c.primary))
        .when(!active, |v| v.border_1().border_color(c.muted_fg.opacity(0.6)))
}
