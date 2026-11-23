use super::*;
use crate::dialog_controls::text;
use gpui_kit::component::{h_flex, v_flex, Icon};

impl Login {
    pub(super) fn form_heading(&self) -> Div {
        let (title, description) = match self.mode {
            Mode::Binding => (
                "绑定手机号，完成登录",
                Some("微信已验证。绑定手机号后，才能进入原助理。"),
            ),
            Mode::Register => ("注册账号", None),
            _ => ("重置密码", None),
        };
        let mut header = v_flex().gap(px(4.)).child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .child(text(title)),
        );
        if let Some(description) = description {
            header = header.child(
                div()
                    .text_xs()
                    .line_height(relative(1.625))
                    .text_color(self.colors.muted_fg)
                    .child(text(description)),
            );
        }
        header
    }
    pub(super) fn binding_progress(&self) -> Div {
        let primary = self.colors.primary;
        h_flex()
            .gap(px(12.))
            .rounded(px(14.))
            .bg(primary.opacity(0.05))
            .px(px(12.))
            .py(px(10.))
            .text_xs()
            .child(
                h_flex()
                    .justify_center()
                    .size(px(24.))
                    .rounded_full()
                    .bg(primary.opacity(0.10))
                    .text_color(primary)
                    .child(
                        Icon::default()
                            .data(include_bytes!("../assets/account/Check.svg"))
                            .size(px(14.)),
                    ),
            )
            .child(div().text_color(primary).child(text("微信验证成功")))
            .child(div().h(px(1.)).flex_1().bg(primary.opacity(0.15)))
            .child(text("绑定手机号"))
    }
}
