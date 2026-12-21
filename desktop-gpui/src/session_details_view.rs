use super::*;
use format::{percent, tokens, TOKEN_FIELDS};
use gpui_kit::component::{spinner::Spinner, Sizable};

fn caption(cx: &App) -> Div {
    div()
        .text_xs()
        .line_height(rems(1.))
        .text_color(Colors::get(cx).muted_fg)
}
fn section(cx: &App) -> Div {
    v_flex()
        .min_w_0()
        .border_b_1()
        .border_color(Colors::get(cx).border)
}
fn small_icon(name: IconName, size: f32) -> Icon {
    Icon::from(name).size(px(size))
}

impl Details {
    fn identity(&self, cx: &App) -> Div {
        let agent = self.summary["agent_type"].as_str().unwrap_or_default();
        let (label, color) = self.status(cx);
        let name = crate::session_manager::builtin_name(agent).unwrap_or(agent);
        section(cx)
            .pb_4()
            .gap_2p5()
            .child(
                div()
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::MEDIUM)
                    .line_clamp(2)
                    .child(
                        self.summary["title"]
                            .as_str()
                            .filter(|t| !t.trim().is_empty())
                            .unwrap_or("未命名会话")
                            .to_owned(),
                    ),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_2()
                    .text_xs()
                    .line_height(rems(1.))
                    .text_color(Colors::get(cx).muted_fg)
                    .child(
                        h_flex()
                            .gap_1p5()
                            .children(
                                crate::agent_glyph::image(agent).map(|i| img(i).size(px(14.))),
                            )
                            .child(name.to_owned()),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(div().size(px(6.)).rounded_full().bg(color))
                            .child(label),
                    )
                    .children(self.model_name.clone()),
            )
    }
    fn status(&self, cx: &App) -> (String, Hsla) {
        let status = self.summary["status"].as_str().unwrap_or_default();
        let fallback = if Colors::get(cx).dark {
            0x6b7280
        } else {
            0x99a1af
        };
        let (label, color) = match status {
            "in_progress" => match self.runtime.as_deref() {
                Some("connected") => ("已连接", fallback),
                Some("disconnected") => ("未连接", fallback),
                Some("connecting") => ("连接中...", fallback),
                Some("error") => ("连接异常", fallback),
                Some("unavailable") => ("连接状态未知", fallback),
                _ => ("进行中", 0xfacc15),
            },
            "pending_review" => ("待复查", 0x2b7fff),
            "completed" => ("已完成", 0x00c950),
            "cancelled" => ("已取消", 0xfb2c36),
            other => (other, fallback),
        };
        (label.into(), rgb(color).into())
    }
    fn overview(&self, cx: &App) -> Div {
        let label = |name, icon| {
            h_flex()
                .gap_1p5()
                .child(small_icon(icon, 14.))
                .child(caption(cx).child(name))
        };
        let total = format::total(&self.stats)
            .map(tokens)
            .unwrap_or_else(|| "—".into());
        div()
            .grid()
            .grid_cols(2)
            .gap_5()
            .border_b_1()
            .border_color(Colors::get(cx).border)
            .py_5()
            .child(
                v_flex()
                    .min_w_0()
                    .gap_2()
                    .child(
                        label(if self.stats["confirmed_consumption"]["amount"].is_null()
                        && self.stats["total_usage"]["estimated_points"].is_number()
                    {
                        "会话累计消费（估算）"
                    } else {
                        "会话累计消费"
                    }, IconName::Coins).text_color(Colors::get(cx).muted_fg),
                    )
                    .child(
                        div()
                            .text_2xl()
                            .line_height(rems(2.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(Colors::get(cx).primary)
                            .child(format::points(&self.stats, true)),
                    ),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .gap_2()
                    .child(caption(cx).child("总计 Token"))
                    .child(
                        div()
                            .text_xl()
                            .line_height(rems(1.75))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(total),
                    )
                    .child(
                        h_flex()
                            .gap_1p5()
                            .mt_2()
                            .text_size(px(11.))
                            .line_height(rems(1.))
                            .text_color(Colors::get(cx).muted_fg)
                            .child(small_icon(IconName::Timer, 12.))
                            .child(format!(
                                "时长 {}",
                                format::duration(&self.summary, &self.stats)
                            )),
                    ),
            )
    }
    fn breakdown(&self, cx: &App) -> Div {
        section(cx)
            .gap_3()
            .py_4()
            .child(
                div()
                    .text_xs()
                    .line_height(rems(1.))
                    .font_weight(FontWeight::MEDIUM)
                    .child("Token 用量"),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap_x_6()
                    .gap_y_4()
                    .children(TOKEN_FIELDS.map(|(key, label, color)| {
                        v_flex()
                            .min_w_0()
                            .gap_1()
                            .child(
                                h_flex()
                                    .gap_1p5()
                                    .child(div().size(px(6.)).rounded_full().bg(rgb(color)))
                                    .child(caption(cx).child(label)),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .line_height(rems(1.25))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(
                                        self.stats["total_usage"][key]
                                            .as_u64()
                                            .map(tokens)
                                            .unwrap_or_else(|| "—".into()),
                                    ),
                            )
                    })),
            )
    }
    fn context(&self, cx: &App) -> Option<Div> {
        let used = self.stats["context_window_used_tokens"].as_u64();
        let max = self.stats["context_window_max_tokens"].as_u64();
        if used.is_none() && max.is_none() {
            return None;
        }
        let percent = percent(&self.stats);
        let label = percent
            .map(|p| format!("{}%", format!("{p:.1}").trim_end_matches(".0")))
            .unwrap_or_else(|| "--".into());
        let count = |v: Option<u64>| v.map(tokens).unwrap_or_else(|| "—".into());
        Some(
            section(cx)
                .py_4()
                .gap_2()
                .child(
                    h_flex()
                        .justify_between()
                        .text_xs()
                        .line_height(rems(1.))
                        .child(div().font_weight(FontWeight::MEDIUM).child("上下文窗口"))
                        .child(label.clone()),
                )
                .child(
                    div()
                        .id("session-context-percent")
                        .role(Role::ProgressIndicator)
                        .aria_label(format!("上下文窗口 {label}"))
                        .h(px(6.))
                        .rounded_sm()
                        .overflow_hidden()
                        .bg(Colors::get(cx).muted)
                        .child(
                            div()
                                .h_full()
                                .w(relative(percent.unwrap_or_default() as f32 / 100.))
                                .bg(rgb(0x00bba7)),
                        ),
                )
                .child(
                    caption(cx)
                        .text_right()
                        .child(format!("{} / {}", count(used), count(max))),
                ),
        )
    }
}
impl Render for Details {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = v_flex()
            .min_w_0()
            .child(self.identity(cx))
            .when(self.loading, |v| {
                v.child(
                    h_flex()
                        .gap_2()
                        .pt_4()
                        .child(Spinner::new().with_size(px(14.)))
                        .child(caption(cx).child(if format::total(&self.stats).is_some() {
                                "正在核对点数…"
                            } else {
                                "正在加载用量与点数…"
                            })),
                )
            })
            .when(self.error, |v| {
                v.child(
                    h_flex()
                        .pt_4()
                        .gap_3()
                        .justify_between()
                        .text_xs()
                        .text_color(Colors::get(cx).danger())
                        .child("加载用量与点数失败")
                        .child(
                            Button::new("retry-session-details")
                                .ghost()
                                .size(px(28.))
                                .p_0()
                                .accessibility_label("刷新")
                                .tooltip("刷新")
                                .child(small_icon(IconName::RefreshCw, 14.))
                                .on_click(cx.listener(|s, _, _, cx| s.load(true, cx))),
                        ),
                )
            })
            .child(self.overview(cx))
            .child(self.breakdown(cx))
            .children(self.context(cx))
            .child(self.metadata(cx));
        div()
            .id("session-details-scroll")
            .w_full()
            .min_h_0()
            .max_h(w.viewport_size().height - px(124.))
            .overflow_y_scroll()
            .child(content)
    }
}
