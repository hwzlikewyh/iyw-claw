use super::*;
impl Question {
    pub(super) fn header(&self, visible: &[usize], c: Colors, cx: &App) -> Div {
        let count = visible
            .iter()
            .filter(|&&i| self.fields[i].answered(cx))
            .count();
        h_flex()
            .flex_shrink_0()
            .items_start()
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .size(px(36.))
                    .justify_center()
                    .rounded(px(10.))
                    .bg(rgba(0x10b9811a))
                    .text_color(rgb(0x047857))
                    .child(glyph("question", 18.)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .gap_1()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_sm()
                            .child(text(if self.review {
                                "确认你填写的信息"
                            } else {
                                "智能体需要你的回答"
                            })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(c.muted_fg)
                            .child(text("确认这些信息后，将按你的要求继续。")),
                    ),
            )
            .when(visible.len() > 1, |r| {
                r.child(
                    div()
                        .text_size(px(10.))
                        .text_color(c.muted_fg)
                        .child(format!("{count} / {}", visible.len())),
                )
            })
    }
    pub(super) fn footer(
        &self,
        count: usize,
        locked: bool,
        failed: bool,
        cx: &Context<Self>,
    ) -> Div {
        let c = Colors::get(cx);
        let label = if self.review || count == 1 {
            "提交"
        } else if self.steps && self.active + 1 < count {
            "下一题"
        } else {
            "确认回答"
        };
        let previous = if self.review {
            "返回修改"
        } else {
            "上一题"
        };
        let right = h_flex()
            .gap_2()
            .ml_auto()
            .child(
                button("question-skip", "跳过", c)
                    .disabled(locked)
                    .on_click(cx.listener(|s, _, _, cx| s.submit(true, cx))),
            )
            .when(self.review || (self.steps && self.active > 0), |r| {
                r.child(
                    button("question-back", previous, c)
                        .disabled(locked)
                        .border_1()
                        .border_color(c.border)
                        .on_click(cx.listener(|s, _, _, cx| {
                            if s.review {
                                s.review = false;
                            } else {
                                s.active = s.active.saturating_sub(1);
                            }
                            cx.notify();
                        })),
                )
            })
            .child(
                button("question-submit", label, c)
                    .bg(c.primary)
                    .text_color(white())
                    .hover(move |b| b.bg(c.primary.opacity(0.9)))
                    .disabled(locked)
                    .on_click(cx.listener(|s, _, _, cx| s.advance(cx))),
            );
        v_flex()
            .flex_shrink_0()
            .gap_3()
            .p_4()
            .border_t_1()
            .border_color(c.border.opacity(0.6))
            .when(failed, |r| {
                r.child(
                    div()
                        .text_xs()
                        .text_color(c.danger())
                        .child(text("提交失败，请重试。")),
                )
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        button("question-later", "稍后填写", c)
                            .disabled(locked)
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.deferred = true;
                                cx.notify();
                            })),
                    )
                    .child(right),
            )
    }
    pub(super) fn navigation(&self, visible: &[usize], locked: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut layouts = h_flex().gap_1();
        for (label, steps) in [("一起填写", false), ("逐题回答", true)] {
            layouts = layouts.child(
                button(label, label, c)
                    .selected(self.steps == steps)
                    .when(self.steps == steps, |b| b.bg(c.muted))
                    .disabled(locked)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.steps = steps;
                        cx.notify();
                    })),
            );
        }
        let mut tabs = h_flex().flex_wrap().gap_1();
        if self.steps {
            for (n, &i) in visible.iter().enumerate() {
                let f = &self.fields[i];
                let mark = if f.answered(cx) {
                    "✓".into()
                } else {
                    (n + 1).to_string()
                };
                tabs = tabs.child(
                    button(("question-tab", n), format!("{mark} {}", f.spec.header), c)
                        .disabled(locked)
                        .selected(self.active == n)
                        .when(self.active == n, |v| {
                            v.text_color(c.primary).border_b_2().border_color(c.primary)
                        })
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.active = n;
                            cx.notify();
                        })),
                );
            }
        }
        v_flex()
            .flex_shrink_0()
            .gap_2()
            .px_4()
            .pb_3()
            .child(layouts)
            .when(self.steps, |v| v.child(tabs))
    }
    pub(super) fn review_row(&self, i: usize, n: usize, locked: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let f = &self.fields[i];
        let value = if f.spec.secret {
            "已填写（内容已隐藏）".into()
        } else {
            f.labels(cx).join("、")
        };
        h_flex()
            .items_start()
            .gap_3()
            .py_3()
            .border_b_1()
            .border_color(c.border.opacity(0.6))
            .child(
                v_flex()
                    .flex_1()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(c.muted_fg)
                            .child(text(f.spec.header.clone())),
                    )
                    .child(div().text_sm().child(text(if value.is_empty() {
                        "未填写".into()
                    } else {
                        value
                    }))),
            )
            .child(
                button(("question-edit", i), "修改回答", c)
                    .disabled(locked)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.review = false;
                        s.active = n;
                        cx.notify();
                    })),
            )
    }
}
