use super::*;
use gpui_kit::base::ElementExt;
const SEGMENTS: [(&str, u32); 4] = [
    ("input", 0x2b7fff),
    ("output", 0x00bc7d),
    ("cacheRead", 0xfe9a00),
    ("cacheWrite", 0xff2056),
];
const AXIS_LABELS: usize = 7;
impl Usage {
    pub(super) fn chart(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let c = Colors::get(cx);
        let metric = if self.points { "totalPoints" } else { "total" };
        let max = self
            .rows
            .iter()
            .map(|r| number(&r[metric]))
            .fold(1., f64::max);
        let mut modes = h_flex()
            .rounded_md()
            .border_1()
            .border_color(c.border)
            .bg(c.muted.opacity(0.3))
            .p_0p5();
        for (points, title) in [(true, "点数"), (false, "Token")] {
            modes = modes.child(
                gpui_kit::base::Button::new(title)
                    .accessibility_label(title)
                    .selected(self.points == points)
                    .h_7()
                    .min_w(rems(4.))
                    .px_3()
                    .rounded(px(4.))
                    .text_xs()
                    .line_height(rems(1.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if points { label(&["table", "points"]) } else { title.to_owned() })
                    .when(self.points == points, |b| {
                        b.bg(c.background)
                            .font_weight(FontWeight::MEDIUM)
                            .shadow_sm()
                    })
                    .when(self.points != points, |b| b.text_color(c.muted_fg))
                    .hover(move |v| v.text_color(c.foreground))
                    .focus_visible(move |v| v.border_1().border_color(c.primary))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.day_hint = None;
                        s.points = points;
                        cx.notify();
                    })),
            );
        }
        let bars = h_flex()
            .items_end()
            .px_1()
            .gap(px(if self.rows.len() > 30 { 1. } else { 4. }))
            .border_b_1()
            .border_color(c.border.opacity(0.7))
            .children(
                self.rows
                    .iter()
                    .enumerate()
                    .map(|(i, row)| self.bar((i, row, max), w, cx)),
            );
        let step = self.rows.len().div_ceil(AXIS_LABELS).max(1);
        let dates = h_flex()
            .text_size(rems(0.625))
            .text_color(c.muted_fg)
            .children(self.rows.iter().enumerate().map(|(i, row)| {
                let show = (i % step == 0
                    && (i as f64) < self.rows.len() as f64 - step as f64 / 2.)
                    || i + 1 == self.rows.len();
                div().flex_1().min_w_0().h_4().whitespace_nowrap()
                    .text_center()
                    .when(self.rows.len() > AXIS_LABELS && i == 0, |v| v.text_left())
                    .when(self.rows.len() > AXIS_LABELS && i + 1 == self.rows.len(), |v| v.text_right())
                    .child(if show {
                    row["date"]
                        .as_str()
                        .unwrap_or_default()
                        .get(5..)
                        .unwrap_or_default()
                        .to_owned()
                } else {
                    String::new()
                })
            }));
        v_flex()
            .gap_4()
            .border_b_1()
            .border_color(c.border)
            .pb_5()
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&["daily", "title"])),
                    )
                    .child(modes),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .justify_between()
                            .text_size(rems(0.6875))
                            .text_color(c.muted_fg)
                            .child(if self.points { "点数" } else { "Token" })
                            .child(token_count(max)),
                    )
                    .child(bars)
                    .child(dates),
            )
            .children(self.day_tooltip(w, cx))
            .when(!self.points, |v| {
                v.child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_4()
                        .gap_y_2()
                        .children(SEGMENTS.map(|(key, color)| {
                            h_flex()
                                .gap_1p5()
                                .child(div().size_2().rounded_sm().bg(rgb(color)))
                                .child(
                                    form::status(&label(&["table", key]), false, cx)
                                        .text_xs()
                                        .line_height(rems(1.)),
                                )
                        })),
                )
            })
    }
    fn bar(&self, (i, row, max): (usize, &Value, f64), w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let value = number(&row[if self.points { "totalPoints" } else { "total" }]);
        let height = if value > 0. {
            (value / max).max(0.01)
        } else {
            0.
        };
        let mut stack = div()
            .flex()
            .flex_col_reverse()
            .w_full()
            .max_w(rems(3.))
            .h(rems((height * 9.) as f32))
            .overflow_hidden()
            .rounded_t_sm();
        if self.points {
            stack = stack.bg(c.primary);
        } else {
            for (key, color) in SEGMENTS {
                let amount = number(&row[key]);
                if amount > 0. && value > 0. {
                    stack = stack.child(
                        div()
                            .w_full()
                            .h(relative((amount / value) as f32))
                            .flex_shrink_0()
                            .bg(rgb(color)),
                    );
                }
            }
        }
        let date = row["date"].as_str().unwrap_or_default();
        let metric = if self.points { label(&["table", "points"]) } else { "Token".into() };
        let amount = if self.points { points(&row["totalPoints"]) } else { requests(&row["total"]) };
        let owner = cx.weak_entity();
        let anchor = w.use_keyed_state(("usage-day-anchor", i), cx, move |w, cx| {
            tooltip::Bar::new((owner, i), w, cx)
        });
        let measure = anchor.clone();
        let focus = anchor.read(cx).focus.clone();
        div()
            .id(("usage-day-bar", i))
            .role(Role::Image)
            .aria_label(format!("{date}: {amount} {metric}"))
            .track_focus(&focus)
            .tab_stop(true)
            .flex()
            .flex_1()
            .min_w_0()
            .h(rems(9.))
            .items_end()
            .justify_center()
            .rounded_sm()
            .hover(move |s| s.bg(c.muted.opacity(0.2)))
            .focus_visible(move |s| s.bg(c.muted.opacity(0.2)).border_2().border_color(c.primary))
            .child(stack)
            .on_prepaint(move |b, _, cx| measure.read(cx).bounds.set(b))
            .on_hover(cx.listener(move |s, over: &bool, _, cx| {
                s.day_hover((i, anchor.read(cx).bounds.get()), *over, cx);
            }))
            .on_key_down(cx.listener(|s, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && s.day_hint.take().is_some() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|s, _: &ScrollEvent, _, cx| {
                if s.day_hint.take().is_some() { cx.notify(); }
            }))
    }
}
