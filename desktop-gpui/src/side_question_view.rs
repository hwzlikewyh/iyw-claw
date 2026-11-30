use super::*;
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{
        button::{Button as ActionButton, ButtonVariants},
        h_flex,
        input::Textarea,
        scroll::ScrollableElement,
        v_flex, ActiveTheme, Disableable, Icon, Sizable,
    },
    prelude::FluentBuilder,
};

impl Render for SidePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .id("side-question-panel")
            .role(Role::Complementary)
            .aria_label("顺便问")
            .h_full()
            .min_h_0()
            .min_w_0()
            .border_l_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .occlude()
            .child(self.header(cx))
            .child(self.messages(cx))
            .child(self.form(cx))
    }
}

impl SidePanel {
    fn header(&self, cx: &Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .px_4()
            .py_3()
            .gap_2()
            .justify_between()
            .flex_shrink_0()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap(rems(0.375))
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(
                                Icon::from(IconName::MessageCircleQuestionMark)
                                    .size(rems(1.))
                                    .text_color(muted),
                            )
                            .child("顺便问"),
                    )
                    .child(div().text_xs().text_color(muted).child("主任务独立继续运行")),
            )
            .child(
                ActionButton::new("close-side-question")
                    .ghost()
                    .size(rems(2.))
                    .rounded_full()
                    .p_0()
                    .accessibility_label("收起侧栏")
                    .tooltip("收起侧栏")
                    .icon(IconName::X)
                    .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
            )
    }

    fn messages(&self, cx: &Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let items = v_flex()
            .id("side-question-log")
            .min_h_0()
            .flex_1()
            .w_full()
            .p_4()
            .gap_4()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(div().text_xs().text_color(muted).child("原生会话上下文 · 单次回答 · 不写入主历史"))
            .when(!self.supported, |p| {
                p.child(div().text_sm().text_color(muted).child(if self.checking {
                    "正在检查侧问能力…"
                } else {
                    UNAVAILABLE
                }))
            })
            .when_some(self.error.clone(), |p, error| {
                p.child(div().text_xs().text_color(cx.theme().danger).child(error))
            })
            .when(self.error.is_some() && !self.supported && !self.checking && self.binding.is_some(), |p| {
                p.child(
                    Button::new("retry-side-capabilities")
                        .accessibility_label("重新检查")
                        .text_xs()
                        .child("重新检查")
                        .on_click(cx.listener(|s, _, _, cx| s.probe(cx))),
                )
            })
            .children(self.history.iter().enumerate().map(|(i, e)| self.entry((i, e), cx)));
        div().relative().flex().min_h_0().flex_1().child(items).vertical_scrollbar(&self.scroll)
    }

    fn entry(&self, (index, entry): (usize, &Entry), cx: &Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let (answer, color) = match &entry.answer {
            Answer::Running => ("正在回答侧问…", muted),
            Answer::Cancelled => ("侧问已取消，主任务不受影响。", muted),
            Answer::Failed(reason) => (reason.as_str(), cx.theme().danger),
            Answer::Completed(answer) => (answer.as_str(), cx.theme().foreground),
        };
        v_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .pb_4()
            .border_b_1()
            .border_color(cx.theme().border)
            .text_sm()
            .line_height(rems(1.25))
            .child(div().rounded_lg().bg(cx.theme().muted).p_3().child(entry.question.clone()))
            .child(div().text_color(color).child(answer.to_owned()))
            .when(matches!(&entry.answer,Answer::Completed(text) if !text.is_empty()), |p| {
                p.child(
                    h_flex().child(
                        ActionButton::new(("append-side-answer", index))
                            .ghost()
                            .small()
                            .accessibility_label("追加到主草稿")
                            .label("追加到主草稿")
                            .on_click(cx.listener(move |s, _, w, cx| s.append(index, w, cx))),
                    ),
                )
            })
    }

    fn form(&self, cx: &Context<Self>) -> Div {
        let action = if self.active.is_some() {
            ActionButton::new("cancel-side-question")
                .outline()
                .small()
                .disabled(self.cancelling)
                .accessibility_label("停止侧问")
                .label("停止侧问")
                .on_click(cx.listener(|s, _, _, cx| s.cancel(cx)))
        } else {
            ActionButton::new("submit-side-question")
                .primary()
                .small()
                .label("提问")
                .accessibility_label("提问")
                .disabled(!self.supported || self.input.read(cx).value().trim().is_empty())
                .on_click(cx.listener(|s, _, w, cx| {
                    let text = s.input.read(cx).value();
                    match s.ask(&text, cx) {
                        Ok(()) => s.input.update(cx, |q, cx| q.set_value("", w, cx)),
                        Err(reason) => {
                            s.error = Some(reason);
                            cx.notify();
                        }
                    }
                }))
        };
        v_flex()
            .p_3()
            .gap_2()
            .flex_shrink_0()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(Textarea::new(&self.input).aria_label("你的侧问").min_h(rems(5.)).max_h(rems(7.5)))
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_size(rems(0.6875))
                            .text_color(cx.theme().muted_foreground)
                            .child("临时保留最近 20 条"),
                    )
                    .child(action),
            )
    }
}
