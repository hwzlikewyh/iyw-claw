use super::*;
#[path = "settings_wecom_secret_view.rs"]
mod secret_view;
impl Wizard {
    fn field(&self, key: &'static str, caption: &str, cx: &Context<Self>) -> Div {
        v_flex()
            .min_w_0()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .child(caption.to_owned()),
            )
            .child(
                Input::new(&self.fields[key])
                    .bg(cx.theme().input.opacity(0.3))
                    .h_9()
                    .rounded(px(26.))
                    .aria_label(caption.to_owned())
                    .disabled(self.busy),
            )
    }
    fn footer(&self, disabled: bool, cx: &Context<Self>) -> Div {
        h_flex()
            .justify_end()
            .gap_2()
            .pt_2()
            .child(
                Button::new("cancel-wecom-setup")
                    .outline()
                    .h_9()
                    .px_3()
                    .rounded(px(26.))
                    .label(label(&["market", "keepDraft"]))
                    .disabled(self.busy)
                    .on_click(|_, w, cx| w.close_dialog(cx)),
            )
            .child(
                Button::new("continue-wecom-setup")
                    .primary()
                    .h_9()
                    .px_3()
                    .rounded(px(26.))
                    .label(label(&["market", "continue"]))
                    .disabled(self.busy || disabled)
                    .on_click(cx.listener(|s, _, w, cx| s.next(w, cx))),
            )
    }
    fn requirements(&self, cx: &Context<Self>) -> Div {
        v_flex()
            .min_w_0()
            .gap_4()
            .child(status(
                self.web_running,
                false,
                &label(&[
                    "market",
                    "wecomAgent",
                    if self.web_running {
                        "webRunning"
                    } else {
                        "webNotRunning"
                    },
                ]),
                cx,
            ))
            .child(self.field("url", &label(&["market", "wecomAgent", "externalUrl"]), cx))
            .child(
                form::status(
                    &label(&["market", "wecomAgent", "externalUrlHint"]),
                    false,
                    cx,
                )
                .text_xs(),
            )
            .child(
                Checkbox::new("wecom-condition-confirmed")
                    .label(label(&["market", "wecomAgent", "conditionConfirm"]))
                    .checked(self.confirmed)
                    .on_click(cx.listener(|s, value: &bool, _, cx| {
                        s.confirmed = *value;
                        cx.notify();
                    })),
            )
            .child(self.footer(!self.confirmed || self.url(cx).is_none(), cx))
    }
    fn guide(&self, wide: bool, cx: &App) -> Div {
        let c = Colors::get(cx);
        let mut guide = v_flex()
            .min_w_0()
            .gap_3()
            .when(wide, |v| v.pr_5().border_r_1())
            .when(!wide, |v| v.pb_5().border_b_1())
            .border_color(c.border)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["market", "wecomAgent", "guideTitle"])),
            );
        for (index, key) in ["corp", "agent", "callback"].into_iter().enumerate() {
            guide = guide.child(
                h_flex()
                    .items_start()
                    .gap_2p5()
                    .child(
                        h_flex()
                            .size_5()
                            .flex_shrink_0()
                            .justify_center()
                            .rounded_full()
                            .bg(c.primary.opacity(0.1))
                            .text_xs()
                            .text_color(c.primary)
                            .child((index + 1).to_string()),
                    )
                    .child(
                        form::status(&label(&["market", "wecomAgent", "guide", key]), false, cx)
                            .text_xs(),
                    ),
            );
        }
        guide
            .child(
                div()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(Hsla::from(rgb(0xf59e0b)).opacity(0.3))
                    .bg(Hsla::from(rgb(0xf59e0b)).opacity(0.05))
                    .child(
                        form::status(&label(&["market", "wecomAgent", "scopeWarning"]), false, cx)
                            .text_xs()
                            .text_color(rgb(0xb45309)),
                    ),
            )
            .child(
                Button::new("wecom-admin-site")
                    .outline()
                    .h_8()
                    .px_3()
                    .rounded(px(26.))
                    .text_sm()
                    .icon(IconName::ExternalLink)
                    .label(label(&["market", "openAdmin"]))
                    .on_click(|_, _, cx| {
                        cx.open_url("https://work.weixin.qq.com/wework_admin/frame")
                    }),
            )
    }
    fn callback(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let url = self
            .url(cx)
            .filter(|_| self.working.is_some())
            .map(|base| {
                format!(
                    "{base}/api/wecom_agent_callback/{}/{}",
                    self.working.as_ref().unwrap()["id"],
                    self.secrets.path
                )
            })
            .unwrap_or_default();
        let copy = url.clone();
        let mut body = v_flex().gap_4().child(
            v_flex()
                .gap_1p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .child(label(&["market", "wecomAgent", "callbackUrl"])),
                )
                .child(
                    h_flex()
                        .min_w_0()
                        .gap_1()
                        .p_1()
                        .pl_3()
                        .rounded_md()
                        .border_1()
                        .border_color(c.border)
                        .bg(c.muted.opacity(0.3))
                        .child(
                            div()
                                .min_w_0()
                                .flex_1()
                                .text_xs()
                                .font_family(cx.theme().mono_font_family.clone())
                                .child(url),
                        )
                        .child(
                            Button::new("copy-wecom-callback")
                                .ghost()
                                .size_8()
                                .rounded(px(26.))
                                .icon(IconName::Copy)
                                .accessibility_label(label(&["market", "copy"]))
                                .tooltip(label(&["market", "copy"]))
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                                }),
                        ),
                ),
        );
        if self.secrets_available {
            body = body
                .child(self.secret_field("token", &self.secrets.token, "Token", cx))
                .child(self.secret_field("aes", &self.secrets.aes, "EncodingAESKey", cx));
        } else {
            body = body.child(
                v_flex()
                    .gap_3()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(c.border)
                    .child(
                        form::status(
                            &label(&["market", "wecomAgent", "credentialsRetained"]),
                            false,
                            cx,
                        )
                        .text_xs(),
                    )
                    .child(
                        Button::new("regenerate-wecom-retained")
                            .outline()
                            .h_8()
                            .px_3()
                            .rounded(px(26.))
                            .text_sm()
                            .icon(IconName::RefreshCw)
                            .label(label(&["market", "regenerate"]))
                            .on_click(cx.listener(|s, _, w, cx| s.regenerate(w, cx))),
                    ),
            );
        }
        body.child(status(
            self.verified,
            !self.verified,
            &label(&[
                "market",
                "wecomAgent",
                if self.verified {
                    "callbackVerified"
                } else {
                    "waitingCallback"
                },
            ]),
            cx,
        ))
        .children(
            self.error
                .as_ref()
                .map(|e| form::status(e, true, cx).text_xs()),
        )
        .child(self.footer(!self.verified, cx))
    }
}
impl Render for Wizard {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_step(w, cx);
        let c = Colors::get(cx);
        let wide = w.viewport_size().width >= px(768.);
        let steps = div()
            .grid()
            .grid_cols(if w.viewport_size().width >= px(640.) {
                4
            } else {
                2
            })
            .gap(px(1.))
            .rounded_md()
            .overflow_hidden()
            .border_1()
            .border_color(c.border)
            .bg(c.border)
            .children((1..=4).map(|step| {
                div()
                    .min_w_0()
                    .p_2p5()
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .bg(if self.step == step {
                        c.background.blend(c.primary.opacity(0.1))
                    } else {
                        c.background
                    })
                    .text_color(if self.step == step {
                        c.primary
                    } else {
                        c.muted_fg
                    })
                    .child(label(&["market", "wecomAgent", "steps", &step.to_string()]))
            }));
        let content = match self.step {
            1 => self.requirements(cx).into_any_element(),
            2 => div()
                .grid()
                .grid_cols(if wide { 2 } else { 1 })
                .gap_5()
                .child(self.guide(wide, cx))
                .child(
                    v_flex()
                        .gap_4()
                        .child(self.field("corp", &label(&["market", "wecomAgent", "corpId"]), cx))
                        .child(self.field(
                            "agent",
                            &label(&["market", "wecomAgent", "agentId"]),
                            cx,
                        ))
                        .child(self.field(
                            "secret",
                            &label(&["market", "wecomAgent", "appSecret"]),
                            cx,
                        ))
                        .children(
                            self.error
                                .as_ref()
                                .map(|e| form::status(e, true, cx).text_xs()),
                        )
                        .child(self.footer(false, cx)),
                )
                .into_any_element(),
            3 => div()
                .grid()
                .grid_cols(if wide { 2 } else { 1 })
                .gap_5()
                .child(self.guide(wide, cx))
                .child(self.callback(cx))
                .into_any_element(),
            _ => self
                .finish
                .clone()
                .map(|view| view.into_any_element())
                .unwrap_or_else(|| div().into_any_element()),
        };
        div()
            .id("wecom-agent-setup-scroll")
            .max_h((w.viewport_size().height * 0.9 - px(110.)).max(px(180.)))
            .overflow_y_scroll()
            .child(v_flex().gap_4().child(steps).child(content))
    }
}
fn status(ok: bool, pending: bool, text: &str, cx: &App) -> Div {
    let c = Colors::get(cx);
    h_flex()
        .gap_2()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(if ok {
            Hsla::from(rgb(0x22c55e)).opacity(0.3)
        } else {
            c.border
        })
        .bg(if ok {
            c.background.blend(Hsla::from(rgb(0x22c55e)).opacity(0.05))
        } else {
            c.background
        })
        .text_xs()
        .text_color(if ok { rgb(0x15803d).into() } else { c.muted_fg })
        .child(
            Icon::from(if ok {
                IconName::CircleCheck
            } else if pending {
                IconName::LoaderCircle
            } else {
                IconName::CircleAlert
            })
            .size_4(),
        )
        .child(text.to_owned())
}
