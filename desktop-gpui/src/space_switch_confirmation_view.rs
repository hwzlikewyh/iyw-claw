use super::*;

fn space_card(name: &str, (label, company, target): (&'static str, bool, bool), cx: &App) -> Div {
    let c = Colors::get(cx);
    h_flex()
        .w_full()
        .min_w_0()
        .gap_3()
        .p_3()
        .rounded(rems(0.75))
        .border_1()
        .bg(if target {
            c.primary.opacity(0.055)
        } else {
            c.muted.opacity(0.35)
        })
        .border_color(if target {
            c.primary.opacity(0.22)
        } else {
            c.border
        })
        .child(
            h_flex()
                .size(rems(2.25))
                .flex_shrink_0()
                .justify_center()
                .rounded(rems(0.65))
                .bg(if target {
                    c.primary.opacity(0.12)
                } else {
                    c.background
                })
                .child(
                    Icon::from(if company {
                        IconName::Building2
                    } else {
                        IconName::UserRound
                    })
                    .size(rems(1.))
                    .text_color(if target {
                        c.primary_text()
                    } else {
                        c.muted_fg
                    }),
                ),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .text_size(rems(0.6875))
                        .text_color(c.muted_fg)
                        .child(label),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(name.to_owned()),
                ),
        )
}

impl Render for SwitchConfirmation {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = Colors::get(cx);
        let modal = self.dialog.clone();
        let action = match (self.busy, self.verify) {
            (true, true) => "核对中…",
            (true, false) => "切换中…",
            (false, true) => "重新核对",
            (false, false) => "确认切换",
        };
        let confirm = Button::new("confirm-space")
            .accessibility_label(action)
            .disabled(self.busy)
            .flex()
            .h(rems(2.25))
            .items_center()
            .justify_center()
            .gap_2()
            .rounded(rems(0.75))
            .px_4()
            .bg(c.primary)
            .text_color(cx.theme().primary_foreground)
            .text_sm()
            .hover(move |s| s.bg(c.primary.opacity(0.9)))
            .when(self.busy, |s| s.opacity(0.6))
            .child(
                Icon::from(if self.verify {
                    IconName::RefreshCw
                } else {
                    IconName::ArrowRight
                })
                .size(rems(0.875)),
            )
            .child(action)
            .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx)));
        v_flex()
            .id("space-switch-confirmation")
            .max_h(w.viewport_size().height - px(32.))
            .overflow_y_scroll()
            .p_6()
            .gap_4()
            .text_color(c.foreground)
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(
                        if self.verify {
                            "核对空间切换结果"
                        } else {
                            "切换到这个空间？"
                        },
                    ))
                    .child(
                        div()
                            .text_sm()
                            .text_color(c.muted_fg)
                            .child("切换后将使用目标空间的服务与权限。"),
                    ),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(space_card(
                        &self.from_name,
                        ("当前空间", self.from_company, false),
                        cx,
                    ))
                    .child(
                        h_flex().justify_center().child(
                            Icon::from(IconName::ArrowDown)
                                .size(rems(0.875))
                                .text_color(c.muted_fg),
                        ),
                    )
                    .child(space_card(
                        &self.target.name,
                        ("目标空间", self.target.org_flag == 2, true),
                        cx,
                    )),
            )
            .child(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(c.muted_fg)
                    .child(Icon::from(IconName::Folder).size(rems(0.875)))
                    .child("本地项目、文件与对话记录会保留。"),
            )
            .children(self.error.clone().map(|error| {
                div()
                    .id("space-switch-error")
                    .role(Role::Status)
                    .rounded(rems(0.5))
                    .p_2()
                    .text_xs()
                    .bg(if self.verify {
                        c.muted
                    } else {
                        c.danger().opacity(0.06)
                    })
                    .text_color(if self.verify { c.muted_fg } else { c.danger() })
                    .child(error)
            }))
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Trigger::new("cancel-space")
                            .outline()
                            .rounded(px(12.))
                            .label("取消")
                            .disabled(self.busy)
                            .on_click(move |_, w, cx| {
                                if let Some(d) = &modal {
                                    NativeDialog::dismiss(d, w, cx);
                                }
                            }),
                    )
                    .child(confirm),
            )
    }
}
