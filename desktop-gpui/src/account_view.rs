use super::*;
use crate::dialog_controls::{font, text, Metrics};
use gpui_kit::base::Button;
use gpui_kit::component::{h_flex, spinner::Spinner, v_flex};
use gpui_kit::prelude::FluentBuilder;

impl Login {
    pub(super) fn link(&self, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
        let label = label.into();
        Button::new(id)
            .accessibility_label(label.clone())
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(self.colors.primary)
            .child(text(label))
    }

    fn tabs(&self, cx: &mut Context<Self>) -> Div {
        let mut row = h_flex()
            .w_full()
            .p(px(4.))
            .gap(px(4.))
            .rounded(px(14.))
            .bg(self.colors.background.blend(self.colors.muted.opacity(0.6)));
        for (tab, label) in [
            (Mode::Wechat, "微信扫码"),
            (Mode::Phone, "验证码登录"),
            (Mode::Password, "密码登录"),
        ] {
            row = row.child(
                Button::new(label)
                    .accessibility_label(label)
                    .disabled(self.busy)
                    .flex()
                    .flex_1()
                    .justify_center()
                    .items_center()
                    .h(px(32.))
                    .rounded(px(10.))
                    .text_size(px(12.))
                    .text_color(self.colors.muted_fg)
                    .child(text(label))
                    .when(self.mode == tab, |b| {
                        b.bg(self.colors.background)
                            .shadow_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(self.colors.foreground)
                    })
                    .on_click(cx.listener(move |s, _, w, cx| s.switch(tab, w, cx))),
            );
        }
        row
    }
    pub(super) fn agreement(&self) -> Div {
        let mut row = h_flex()
            .justify_center()
            .gap(px(3.))
            .text_color(self.colors.muted_fg)
            .text_size(px(11.))
            .line_height(relative(1.625))
            .child(text("继续即表示同意"));
        for (index, (label, url)) in [
            ("用户协议", "https://account.iyw.cn/protocol/platform.html"),
            ("隐私协议", "https://account.iyw.cn/protocol/privacy.html"),
        ]
        .into_iter()
        .enumerate()
        {
            if index > 0 {
                row = row.child(text("和"));
            }
            row = row.child(
                self.link(label, label)
                    .text_size(px(11.))
                    .line_height(relative(1.625))
                    .on_click(move |_, _, cx| cx.open_url(url)),
            );
        }
        row
    }
    fn wechat(&self, w: &Window, cx: &mut Context<Self>) -> Div {
        let mut frame = h_flex()
            .size(px(192.))
            .flex_shrink_0()
            .justify_center()
            .rounded(px(18.))
            .border_1()
            .border_color(self.colors.border)
            .shadow_sm();
        if let Some(image) = &self.qr {
            frame = frame.child(img(image.clone()).size(px(160.)));
        } else if self.loading_qr && w.is_visible() && !cx.reduce_motion() {
            frame = frame.child(Spinner::new());
        } else {
            frame = frame.child(
                gpui_kit::component::Icon::default()
                    .data(include_bytes!("../assets/account/QrCode.svg"))
                    .size(px(32.))
                    .text_color(self.colors.muted_fg.opacity(0.4)),
            );
        }
        v_flex()
            .items_center()
            .gap(px(16.))
            .py(px(8.))
            .child(
                v_flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::MEDIUM)
                            .child(text("使用微信登录")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(self.colors.muted_fg)
                            .child(text("微信扫一扫，确认后即可继续。")),
                    ),
            )
            .child(frame)
            .when(self.error.is_empty() && !self.loading_qr, |view| view.child(
                h_flex()
                    .gap(px(8.))
                    .text_xs()
                    .text_color(self.colors.muted_fg)
                    .child(div().size(px(6.)).rounded_full().bg(self.colors.primary))
                    .child(text("等待扫码与确认")),
            ))
            .when(!self.error.is_empty(), |s| s.child(self.inline_error()))
            .child(
                Metrics::new(1., cx)
                    .button("refresh-qr", "刷新二维码", false)
                    .bg(self.colors.field())
                    .text_color(self.colors.foreground)
                    .border_color(self.colors.border)
                    .h(px(32.))
                    .w(px(104.))
                    .text_size(px(12.))
                    .relative()
                    .pl(px(33.))
                    .child(
                        div().absolute().left(px(12.)).top(px(9.)).child(
                            gpui_kit::component::Icon::default()
                                .data(include_bytes!("../assets/account/RefreshCw.svg"))
                                .size(px(14.)),
                        ),
                    )
                    .rounded(px(10.))
                    .disabled(self.loading_qr)
                    .on_click(cx.listener(|s, _, w, cx| s.load_qr(w, cx))),
            )
            .child(self.agreement())
    }
}
impl Render for Login {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.colors = crate::appearance::Colors::get(cx);
        let m = Metrics::new(self.scale.get(), cx);
        if self.mode == Mode::Logout {
            return self.logout_panel(cx);
        }
        if matches!(self.mode, Mode::Checking | Mode::CheckFailed) {
            return self.check_status(cx);
        }
        let title = if self.gate {
            "登录 原助理"
        } else if self.mode == Mode::Logout {
            "退出当前账户？"
        } else {
            "iyw 账号"
        };
        let description = match self.mode {
            Mode::Profile => "当前账号已登录。",
            Mode::Logout => "退出后需重新登录才能使用账户服务。本地项目和会话将保留。",
            _ if self.gate => "登录后才能安装并使用 Agent。",
            _ => "登录后可查看账号信息和点数。",
        };
        let padding = if f32::from(w.viewport_size().width) < 640. {
            20.
        } else {
            24.
        };
        let head = v_flex()
            .gap(m.dp(6.))
            .px(m.dp(padding))
            .py(m.dp(20.))
            .pr(m.dp(56.))
            .bg(self
                .colors
                .background
                .blend(self.colors.muted.opacity(0.15)))
            .border_b_1()
            .border_color(self.colors.border)
            .child(
                div()
                    .text_size(m.dp(18.))
                    .line_height(m.dp(28.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(title)),
            )
            .child(
                div()
                    .text_size(m.dp(14.))
                    .text_color(self.colors.muted_fg)
                    .child(text(description)),
            );
        let mut body = v_flex().p(m.dp(padding)).gap(m.dp(24.));
        if matches!(self.mode, Mode::Register | Mode::Reset | Mode::Binding) {
            body = body.gap(m.dp(20.)).child(self.form_heading());
        }
        if matches!(self.mode, Mode::Wechat | Mode::Phone | Mode::Password) {
            body = body.child(self.tabs(cx));
        }
        if !self.notice.is_empty() {
            body = body.child(
                div()
                    .rounded(m.dp(14.))
                    .p(m.dp(12.))
                    .bg(self.colors.primary.opacity(0.05))
                    .text_color(self.colors.primary)
                    .text_xs()
                    .child(text(self.notice.clone())),
            );
        }
        let section = match self.mode {
            Mode::Wechat => self.wechat(w, cx),
            Mode::Steps => self.steps(cx),
            Mode::Profile => self.profile_panel(cx),
            _ => self.fields(w, cx),
        };
        body = body.child(section);
        if !self.error.is_empty() && matches!(self.mode, Mode::Profile | Mode::Logout) {
            body = body.child(
                div()
                    .text_xs()
                    .p_3()
                    .rounded_lg()
                    .bg(self.colors.danger().opacity(0.05))
                    .text_color(self.colors.danger())
                    .child(text(self.error.clone())),
            );
        }
        v_flex()
            .relative()
            .font(font())
            .text_color(self.colors.foreground)
            .text_size(m.dp(14.))
            .line_height(m.dp(20.))
            .child(head)
            .child(
                div()
                    .id("account-body")
                    .max_h((w.viewport_size().height - px(142.)).max(px(80.)))
                    .overflow_y_scroll()
                    .child(body),
            )
            .when(!self.gate, |s| s.child(m.close()))
    }
}
