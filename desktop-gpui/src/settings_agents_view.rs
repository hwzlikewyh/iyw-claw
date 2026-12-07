use super::*;
use gpui_kit::component::Icon;

impl Render for Agents {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let viewport = f32::from(w.viewport_size().width);
        let body_width = viewport - if viewport >= 768. { 208. } else { 0. };
        let wide = body_width >= 1024.;
        let header = h_flex()
            .pb_4()
            .gap_2p5()
            .child(
                h_flex()
                    .size_7()
                    .justify_center()
                    .rounded_md()
                    .bg(c.muted)
                    .child(Icon::from(IconName::Bot).size_4().text_color(c.muted_fg)),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        div()
                            .text_base()
                            .line_height(rems(1.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&["title"])),
                    )
                    .child(
                        form::status(&label(&["description"]), false, cx)
                            .mt_0p5()
                            .text_xs()
                            .line_height(rems(1.)),
                    ),
            );
        let list = self
            .agent_list(cx)
            .when(wide, |v| v.w(px(320.)).flex_shrink_0())
            .when(!wide, |v| v.max_h(rems(18.)));
        let mut details = v_flex()
            .min_w_0()
            .min_h_0()
            .flex_1()
            .overflow_hidden()
            .rounded(rems(0.625))
            .border_1()
            .border_color(c.border)
            .bg(c.panel);
        if let Some(agent) = self.agent() {
            details = details.child(self.overview(agent, cx)).child(
                div()
                    .id("agent-version-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_4()
                    .child(self.version_view(cx)),
            );
        } else {
            details = details.child(form::status(&label(&["emptyNoAgent"]), false, cx).p_4());
        }
        let panels = div()
            .flex()
            .min_h_0()
            .flex_1()
            .gap_3()
            .when(!wide, |v| v.flex_col())
            .child(list)
            .child(details);
        v_flex()
            .size_full()
            .p_5()
            .child(header)
            .child(self.concurrency_view(cx))
            .children(self.error.as_ref().map(|e| {
                form::status(e, true, cx)
                    .mb_3()
                    .text_xs()
                    .line_height(rems(1.))
            }))
            .when(!self.message.is_empty(), |v| {
                v.child(
                    form::status(&self.message, false, cx)
                        .mb_3()
                        .text_xs()
                        .line_height(rems(1.)),
                )
            })
            .child(panels)
    }
}
impl Agents {
    fn concurrency_view(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let labels = v_flex()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .line_height(rems(1.25))
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["concurrency", "limitLabel"])),
            )
            .child(
                form::status(
                    &label(&["concurrency", "limitHint"])
                        .replace("{min}", "1")
                        .replace("{max}", "40"),
                    false,
                    cx,
                )
                .text_xs()
                .line_height(rems(1.)),
            );
        let controls = h_flex()
            .gap_2()
            .child(
                Input::new(&self.concurrency).bg(cx.theme().input.opacity(0.3))
                    .w(rems(6.))
                    .h_9()
                    .rounded(px(26.))
                    .disabled(self.loading || self.busy)
                    .aria_label("单会话最大并行子智能体数"),
            )
            .child(
                Button::new("save-agent-concurrency")
                    .primary()
                    .h_8()
                    .px_3()
                    .rounded(px(26.))
                    .text_sm()
                    .line_height(rems(1.25))
                    .icon(IconName::Save)
                    .label("保存")
                    .disabled(self.loading || self.busy || self.concurrency_settings.is_null())
                    .on_click(cx.listener(|s, _, w, cx| s.save_limit(w, cx))),
            );
        v_flex()
            .mb_3()
            .p_4()
            .gap_3()
            .rounded(rems(0.625))
            .border_1()
            .border_color(c.border)
            .bg(c.panel)
            .child(
                h_flex()
                    .gap_2()
                    .child(Icon::from(IconName::Gauge).size_4().text_color(c.muted_fg))
                    .child(
                        div()
                            .text_sm()
                            .line_height(rems(1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label(&["concurrency", "title"])),
                    ),
            )
            .child(
                form::status(&label(&["concurrency", "description"]), false, cx)
                    .text_xs()
                    .line_height(rems(1.25)),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .items_end()
                    .justify_between()
                    .gap_3()
                    .child(labels)
                    .child(controls),
            )
    }
}
