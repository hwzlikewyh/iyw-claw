use super::*;
use gpui_kit::{assets::IconName, base::Button, component::tooltip::Tooltip};

impl Activity {
    pub(crate) fn assistant_detail(&self, cx: &App) -> Div {
        let muted = Colors::get(cx).muted_fg;
        let mut row = h_flex().min_w_0().flex_wrap().gap_x_2().child(
            div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(text(self.phase.clone()))
        );
        if let Some(elapsed) = self.elapsed() {
            row = row.child(div().text_size(px(11.)).text_color(muted).child(text(data::elapsed(elapsed))));
        }
        gpui_kit::component::v_flex().min_w_0().gap_1().child(row)
            .child(div().text_xs().text_color(muted).child(text(self.detail())))
    }

    fn status_content(&self, cx: &App) -> Div {
        let c = Colors::get(cx);
        let detail = self.detail();
        let mut status = h_flex()
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .gap_x_2()
            .gap_y(px(3.))
            .child(self.mark(cx))
            .child(
                div()
                    .id("composer-activity-phase")
                    .role(Role::Status)
                    .aria_label(self.phase.clone())
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(c.foreground)
                    .child(text(self.phase.clone())),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex_basis(px(192.))
                    .text_color(c.muted_fg.opacity(0.75))
                    .line_height(px(18.))
                    .child(text(detail)),
            );
        if let Some(elapsed) = self.elapsed() {
            status = status.child(
                div()
                    .ml_auto()
                    .flex_shrink_0()
                    .text_color(c.muted_fg.opacity(0.7))
                    .child(text(data::elapsed(elapsed))),
            );
        }
        status
    }
    fn mark(&self, cx: &App) -> AnyElement {
        let color = Colors::get(cx).primary;
        if self.attention {
            Icon::from(IconName::CircleDot).size(px(12.)).text_color(color).into_any_element()
        } else {
            crate::running_badge::spinner(px(12.), color, crate::running_badge::ACTIVITY_PERIOD)
                .into_any_element()
        }
    }
    fn detail(&self) -> String {
        if !self.tool.is_empty() && !self.attention {
            if let Some((elapsed, silence)) = self
                .age(self.tool_started)
                .zip(self.age(self.last_tool_output))
            {
                return format!(
                    "{}已运行 {} 秒 · {} 秒无新输出",
                    self.tool,
                    elapsed.as_secs(),
                    silence.as_secs()
                );
            }
        }
        self.detail.clone()
    }
}
impl Render for Activity {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.active {
            return div();
        }
        let c = Colors::get(cx);
        let owner = self.owner.clone();
        let status = self.status_content(cx);
        let button = Button::new("return-to-turn-activity")
            .accessibility_label("返回当前进度")
            .flex()
            .w_full()
            .min_w_0()
            .items_center()
            .gap_2()
            .text_xs()
            .text_color(c.muted_fg)
            .rounded(px(2.))
            .child(status)
            .child(
                Icon::from(IconName::CornerUpLeft)
                    .size(px(12.))
                    .text_color(c.muted_fg.opacity(0.6)),
            )
            .tooltip(|w, cx| Tooltip::new("返回当前进度").build(w, cx))
            .on_click(move |_, _, cx| {
                let _ = owner.update(cx, |s, cx| {
                    s.history.layout.set_follow_mode(FollowMode::Tail);
                    s.reading_history = false;
                    cx.notify();
                });
            });
        div()
            .w_full()
            .max_w(px(866.))
            .px_4()
            .pt(px(6.))
            .pb_2()
            .child(h_flex().min_h(px(24.)).min_w_0().child(button))
    }
}
