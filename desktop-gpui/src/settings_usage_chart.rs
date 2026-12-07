use super::*;
const SEGMENTS: [(&str, u32); 4] = [
    ("input", 0x3b82f6),
    ("output", 0x10b981),
    ("cacheRead", 0xf59e0b),
    ("cacheWrite", 0xf43f5e),
];
const AXIS_LABELS: usize = 7;
impl Usage {
    pub(super) fn chart(&self, cx: &Context<Self>) -> Div {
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
                    .on_click(cx.listener(move |s, _, _, cx| {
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
                    .map(|(i, row)| self.bar((i, row), max, cx)),
            );
        let step = self.rows.len().div_ceil(AXIS_LABELS).max(1);
        let dates = h_flex()
            .text_size(rems(0.625))
            .text_color(c.muted_fg)
            .children(self.rows.iter().enumerate().map(|(i, row)| {
                let show = (i % step == 0
                    && (i as f64) < self.rows.len() as f64 - step as f64 / 2.)
                    || i + 1 == self.rows.len();
                div().flex_1().min_w_0().h_4().text_center().child(if show {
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
    fn bar(&self, (i, row): (usize, &Value), max: f64, cx: &Context<Self>) -> impl IntoElement {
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
        let hint = format!(
            "{}\n点数：{}\n输入：{}\n输出：{}\n缓存读取：{}\n缓存写入：{}",
            row["date"].as_str().unwrap_or_default(),
            points(&row["totalPoints"]),
            count(&row["input"]),
            count(&row["output"]),
            count(&row["cacheRead"]),
            count(&row["cacheWrite"])
        );
        div()
            .id(("usage-day-bar", i))
            .role(Role::Image)
            .aria_label(hint.clone())
            .tab_stop(true)
            .flex()
            .flex_1()
            .min_w_0()
            .h(rems(9.))
            .items_end()
            .justify_center()
            .rounded_sm()
            .hover(move |s| s.bg(c.muted.opacity(0.2)))
            .child(stack)
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
    }
}
