use super::*;
use crate::dialog_controls::{text, Metrics};
use gpui_kit::component::{
    h_flex,
    input::{Input, InputContentType},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;
impl Login {
    fn field(&self, label: &'static str, input: Input) -> Div {
        v_flex()
            .gap(px(8.))
            .child(
                div()
                    .line_height(relative(1.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(label)),
            )
            .child(input)
    }
    pub(super) fn fields(&self, w: &Window, cx: &mut Context<Self>) -> Div {
        let m = Metrics::new(self.scale.get(), cx);
        let is_password = self.mode == Mode::Password;
        let mut form = v_flex().w_full().max_w(px(384.)).gap(px(20.));
        if self.mode == Mode::Binding {
            form = form.child(self.binding_progress());
        }
        if matches!(self.mode, Mode::Register | Mode::Reset) {
            form = form.child(
                self.link("back-login", "返回登录")
                    .h(m.dp(28.))
                    .flex()
                    .items_center()
                    .gap(m.dp(6.))
                    .text_color(self.colors.muted_fg)
                    .flex_row_reverse()
                    .justify_end()
                    .child(
                        gpui_kit::component::Icon::default()
                            .data(include_bytes!("../assets/account/ArrowLeft.svg"))
                            .size(m.dp(12.)),
                    )
                    .on_click(cx.listener(|s, _, w, cx| s.switch(Mode::Password, w, cx))),
            );
        }
        let name = if is_password { "账号" } else { "手机号" };
        let input = m
            .field(&self.identity, name, self.busy)
            .bg(self.colors.field())
            .border_color(self.colors.border)
            .text_color(self.colors.foreground)
            .content_type(if is_password {
                InputContentType::Username
            } else {
                InputContentType::TelephoneNumber
            });
        form = if is_password {
            form.child(self.field(name, input))
        } else {
            form.child(
                v_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .line_height(relative(1.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(text(name)),
                    )
                    .child(
                        div().relative().child(input.pl(px(56.))).child(
                            div()
                                .absolute()
                                .left(px(12.))
                                .top(px(8.))
                                .pr_2()
                                .border_r_1()
                                .text_xs()
                                .child("+86"),
                        ),
                    ),
            )
        };
        if !is_password {
            let remaining = self.remaining();
            let send = self
                .link(
                    "send-code",
                    if remaining > 0 {
                        format!("{remaining} 秒后重发")
                    } else {
                        "获取验证码".into()
                    },
                )
                .h(m.dp(24.))
                .line_height(m.dp(24.))
                .disabled(self.busy || remaining > 0)
                .on_click(cx.listener(|s, _, w, cx| s.send_code(w, cx)));
            form = form.child(
                v_flex()
                    .gap_2()
                    .child(h_flex().justify_between().child(text("验证码")).child(send))
                    .child(self.verification_code(w, cx)),
            );
        }
        if matches!(self.mode, Mode::Password | Mode::Register | Mode::Reset) {
            let label = if is_password { "密码" } else { "新密码" };
            let input = m
                .field(&self.password, label, self.busy)
                .bg(self.colors.field())
                .border_color(self.colors.border)
                .text_color(self.colors.foreground)
                .content_type(InputContentType::Password)
                .mask_toggle();
            form = form.child(self.field(label, input));
        }
        if is_password {
            form = form.child(
                h_flex()
                    .justify_between()
                    .child(
                        self.link("register", "注册账号")
                            .disabled(self.busy)
                            .on_click(cx.listener(|s, _, w, cx| s.switch(Mode::Register, w, cx))),
                    )
                    .child(
                        self.link("reset", "忘记密码？")
                            .text_color(self.colors.muted_fg)
                            .disabled(self.busy)
                            .on_click(cx.listener(|s, _, w, cx| s.switch(Mode::Reset, w, cx))),
                    ),
            );
        }
        if !is_password {
            let hint = match self.mode {
                Mode::Binding => "验证后的手机号将与当前微信关联，用于登录与账号找回。",
                Mode::Phone => "未注册的手机号验证后，将自动创建账号。",
                _ => "密码需为 6–25 位，包含字母、数字、特殊字符中的至少两类。",
            };
            form = form.child(
                div()
                    .mt(m.dp(-8.))
                    .text_size(m.dp(11.))
                    .line_height(relative(1.625))
                    .text_color(self.colors.muted_fg)
                    .child(text(hint)),
            );
        }
        if let Some(challenge) = &self.challenge {
            form = form.child(self.challenge_panel(challenge, cx));
        }
        if !self.error.is_empty() {
            form = form.child(self.inline_error());
        }
        let submit = match self.mode {
            Mode::Reset => "重置密码",
            Mode::Register => "注册并继续",
            Mode::Binding => "绑定并继续",
            _ => "登录 / 注册",
        };
        form = form
            .child(
                m.button("sign-in", submit, true)
                    .w_full()
                    .h(px(40.))
                    .rounded(px(14.))
                    .bg(self.colors.primary)
                    .when(!self.busy, |b| {
                        b.child(
                            gpui_kit::component::Icon::default()
                                .data(include_bytes!("../assets/account/ArrowRight.svg"))
                                .size(m.dp(14.)),
                        )
                    })
                    .disabled(self.busy || self.challenge.is_some())
                    .on_click(cx.listener(|s, _, w, cx| s.submit(w, cx))),
            )
            .when(self.mode == Mode::Binding, |v| {
                v.child(
                    self.link("rescan", "返回，重新扫码")
                        .disabled(self.busy)
                        .on_click(cx.listener(|s, _, w, cx| s.switch(Mode::Wechat, w, cx))),
                )
            })
            .child(self.agreement())
            .child(
                h_flex()
                    .justify_center()
                    .gap(m.dp(6.))
                    .child(
                        gpui_kit::component::Icon::default()
                            .data(include_bytes!("../assets/account/ShieldCheck.svg"))
                            .size(m.dp(12.)),
                    )
                    .h(m.dp(24.))
                    .line_height(m.dp(24.))
                    .text_size(m.dp(10.))
                    .text_color(self.colors.muted_fg)
                    .child(text("账号凭证由当前主机安全管理")),
            );
        v_flex().w_full().items_center().child(form)
    }
}
