pub(super) use super::super::navigation::glyph;
use super::*;
use data::bytes;

impl Performance {
    fn heading(&self, cx: &Context<Self>) -> Div {
        h_flex()
            .flex_wrap()
            .justify_between()
            .gap_3()
            .pb_1()
            .child(
                h_flex()
                    .gap(px(10.))
                    .child(
                        h_flex()
                            .size(px(28.))
                            .justify_center()
                            .rounded(px(8.))
                            .bg(Colors::get(cx).muted)
                            .child(glyph("Activity", 16.)),
                    )
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text("性能监控")),
                    ),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(text("自动刷新"))
                    .child(
                        Switch::new("perf-auto")
                            .checked(self.auto_enabled)
                            .accessibility_label("自动刷新")
                            .on_change(cx.listener(|s, v, w, cx| s.auto_refresh(*v, w, cx))),
                    )
                    .child(
                        Button::new("perf-refresh")
                            .outline()
                            .small()
                            .h(px(32.))
                            .rounded_full()
                            .icon(glyph("RefreshCw", 14.))
                            .label("刷新")
                            .accessibility_label("刷新")
                            .disabled(self.loading)
                            .on_click(cx.listener(|s, _, _, cx| s.fetch(cx))),
                    ),
            )
    }
    fn summary(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        let stats = self.stats.as_ref();
        let fields = [
            (
                "私有内存",
                bytes(stats.and_then(|s| s.private_memory_used_bytes)),
            ),
            (
                "工作集",
                bytes(stats.map(|s| s.processes.iter().map(|p| p.memory_bytes).sum())),
            ),
            (
                "CPU 使用率",
                stats.map_or_else(|| "不可用".into(), |s| format!("{:.1}%", s.cpu_usage)),
            ),
            (
                "进程数",
                stats.map_or_else(|| "不可用".into(), |s| s.processes.len().to_string()),
            ),
        ];
        let mut row = h_flex().flex_wrap().gap_3().pb_3();
        for (label, value) in fields {
            row = row.child(
                v_flex()
                    .flex_1()
                    .min_w(rems(6.5))
                    .gap_1()
                    .child(div().text_xs().text_color(c.muted_fg).child(text(label)))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_lg().line_height(rems(1.5))
                            .child(value),
                    ),
            );
        }
        v_flex().border_y_1().border_color(c.border).py_3()
            .child(row)
            .when_some(stats.and_then(|s| s.system_memory.as_ref()), |v, m| {
                v.child(buffers::pressure(m, c).border_t_1().border_color(c.border.opacity(0.6)).pt_3())
            })
    }
    fn idle(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let disabled = self.saving || !self.limit_loaded;
        let body = v_flex().flex_1().min_w(rems(12.)).gap_1()
            .child(div().font_weight(FontWeight::MEDIUM).child("空闲智能体常驻数量"))
            .child(div().text_xs().line_height(rems(1.25)).text_color(c.muted_fg)
                .child("限制空闲会话可减少内存使用。正在生成、有待发消息或无法可靠恢复的会话会保留。"));
        let controls = self.idle_controls(disabled, cx);
        v_flex().gap_2()
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_4()
                    .child(body)
                    .child(controls),
            )
            .when_some(self.limit_error.clone(), |v, msg| {
                v.child(
                    h_flex()
                        .gap_2()
                        .child(div().text_xs().text_color(c.danger()).child(text(msg)))
                        .when(!self.limit_loaded, |r| {
                            r.child(
                                Button::new("idle-retry")
                                    .ghost()
                                    .small()
                                    .label("重试")
                                    .on_click(cx.listener(|s, _, w, cx| s.read_limit(w, cx))),
                            )
                        }),
                )
            })
    }

    fn idle_controls(&self, disabled: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let toggle = Switch::new("idle-unlimited")
            .accessibility_label("不限空闲 Agent 数量")
            .checked(self.unlimited).disabled(disabled)
            .on_change(cx.listener(|s, value, w, cx| {
                s.unlimited = *value;
                s.feedback = None;
                s.limit_error = None;
                if !*value && s.limit.read(cx).value().trim().is_empty() {
                    s.limit.update(cx, |field, cx| field.set_value("4", w, cx));
                }
                cx.notify();
            }));
        let save = Button::new("idle-save").outline().small()
            .h_8().px_3().rounded_full().label("保存")
            .accessibility_label("保存").loading(self.saving)
            .disabled(disabled || !self.limit_changed(cx))
            .on_click(cx.listener(|s, _, w, cx| s.save_limit(w, cx)));
        h_flex().gap_2()
            .child(div().text_sm().text_color(c.muted_fg).child("不限"))
            .child(toggle)
            .when(!self.unlimited, |v| v.child(div().w_20().child(
                Styled::h(Input::new(&self.limit)
                    .aria_label("空闲 Agent 常驻数量")
                    .rounded_full().px_3().disabled(disabled), rems(2.)),
            )))
            .child(save)
    }
}
impl Render for Performance {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let page = v_flex()
            .w_full()
            .p_5()
            .gap_5()
            .text_sm()
            .child(self.heading(cx))
            .when_some(self.error.clone(), |v, e| {
                v.child(div().text_color(c.danger()).child(text(e)))
            })
            .child(self.summary(cx))
            .child(self.idle(cx))
            .when_some(self.feedback.clone(), |v, msg| {
                v.child(div().text_xs().child(text(msg)))
            })
            .child(self.processes(w, cx));
        div()
            .id("performance-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(page)
    }
}
