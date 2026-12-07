use super::*;
impl Setup {
    fn auth_view(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let wide = w.viewport_size().width >= px(768.);
        let mut guide = v_flex()
            .gap_3()
            .pb_5()
            .when(wide, |v| v.pr_5().pb_0().border_r_1())
            .when(!wide, |v| v.border_b_1())
            .border_color(c.border)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(label(&["market", "guides", &self.kind, "title"])),
            );
        for (index, key) in ["one", "two", "three"].into_iter().enumerate() {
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
                            .text_size(rems(0.6875))
                            .text_color(c.primary)
                            .child((index + 1).to_string()),
                    )
                    .child(
                        form::status(&label(&["market", "guides", &self.kind, key]), false, cx)
                            .text_xs(),
                    ),
            );
        }
        let url = match self.kind.as_str() {
            "lark" => "https://open.feishu.cn/app",
            "dingtalk" => "https://open-dev.dingtalk.com/",
            _ => "https://work.weixin.qq.com/wework_admin/frame",
        };
        guide = guide.child(
            Button::new("channel-admin-site")
                .outline()
                .h_8()
                .px_3()
                .rounded(px(26.))
                .text_sm()
                .icon(IconName::ExternalLink)
                .label(label(&["market", "openAdmin"]))
                .on_click(move |_, _, cx| cx.open_url(url)),
        );
        let mut fields = v_flex().gap_4();
        if self.kind == "lark" {
            let mut region = h_flex()
                .gap_1()
                .p_1()
                .rounded_md()
                .border_1()
                .border_color(c.border);
            for key in ["feishu", "lark"] {
                region = region.child(
                    Button::new(key)
                        .h_8()
                        .px_3()
                        .rounded(px(26.))
                        .flex_1()
                        .text_sm()
                        .when(self.region == key, |b| b.secondary())
                        .when(self.region != key, |b| b.ghost())
                        .label(label(&["qr", "regions", key]))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.region = key;
                            cx.notify();
                        })),
                );
            }
            fields = fields.child(
                v_flex()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .child(label(&["qr", "larkRegion"])),
                    )
                    .child(region),
            );
        }
        fields = fields
            .child(self.credentials(cx))
            .children(
                self.error
                    .as_ref()
                    .map(|error| form::status(error, true, cx).text_xs()),
            )
            .child(
                Button::new("start-channel-qr")
                    .primary()
                    .h_9()
                    .px_3()
                    .w_full()
                    .rounded(px(26.))
                    .text_sm()
                    .icon(IconName::ScanLine)
                    .label(label(&["qr", "start"]))
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| s.authenticate(true, w, cx))),
            )
            .child(
                h_flex()
                    .gap_3()
                    .child(div().h(px(1.)).flex_1().bg(c.border))
                    .child(form::status(&label(&["qr", "manualDivider"]), false, cx).text_xs())
                    .child(div().h(px(1.)).flex_1().bg(c.border)),
            )
            .child(self.footer(false, cx));
        div()
            .grid()
            .grid_cols(if wide { 2 } else { 1 })
            .gap_5()
            .child(guide)
            .child(fields)
    }
    fn finish_view(&self, cx: &Context<Self>) -> Div {
        v_flex()
            .gap_4()
            .child(self.field("name", &label(&["channelName"]), cx))
            .when(self.mode == Mode::Edit, |v| v.child(self.credentials(cx)))
            .child(self.agent_field(cx))
            .when(self.kind == "wecom_agent", |v| {
                v.child(self.field("user_id", &label(&["market", "defaultUserId"]), cx))
                    .child(
                        form::status(&label(&["market", "defaultUserIdHint"]), false, cx).text_xs(),
                    )
            })
            .child(self.daily_fields(cx))
            .when(
                self.mode == Mode::Edit && self.kind == "wecom_ai_bot",
                |v| {
                    v.child(
                        h_flex()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(label(&["groupAutoReply"])),
                            )
                            .child(
                                Switch::new("channel-group-reply")
                                    .checked(self.group)
                                    .disabled(self.busy)
                                    .on_click(cx.listener(|s, value: &bool, _, cx| {
                                        s.group = *value;
                                        cx.notify();
                                    })),
                            ),
                    )
                },
            )
            .children(
                self.error
                    .as_ref()
                    .map(|error| form::status(error, true, cx).text_xs()),
            )
            .child(self.footer(true, cx))
    }
    fn footer(&self, finish: bool, cx: &Context<Self>) -> Div {
        h_flex()
            .justify_end()
            .gap_2()
            .pt_2()
            .child(
                Button::new("cancel-channel-setup")
                    .outline()
                    .h_9()
                    .px_3()
                    .rounded(px(26.))
                    .text_sm()
                    .label(if self.mode == Mode::Edit {
                        label(&["cancel"])
                    } else {
                        label(&["market", "keepDraft"])
                    })
                    .disabled(self.busy)
                    .on_click(|_, w, cx| w.close_dialog(cx)),
            )
            .child(
                Button::new("submit-channel-setup")
                    .primary()
                    .h_9()
                    .px_3()
                    .rounded(px(26.))
                    .text_sm()
                    .label(if self.mode == Mode::Edit {
                        label(&["save"])
                    } else if finish {
                        label(&["market", "enableChannel"])
                    } else {
                        label(&["market", "verifyCredential"])
                    })
                    .disabled(self.busy || (finish && self.value("name", cx).is_empty()))
                    .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
            )
    }
}
impl Render for Setup {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("channel-setup-scroll")
            .max_h((w.viewport_size().height * 0.9 - px(110.)).max(px(180.)))
            .overflow_y_scroll()
            .child(if self.mode == Mode::Authenticate {
                self.auth_view(w, cx)
            } else {
                self.finish_view(cx)
            })
    }
}
