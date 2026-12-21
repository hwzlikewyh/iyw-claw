use super::*;
use crate::dialog_controls::{text, Metrics};
use gpui_kit::{
    component::{h_flex, input::InputContentType},
    prelude::FluentBuilder,
};

pub(super) const CODE_LENGTH: usize = 6;
const PHONE_LENGTH: usize = 11;

impl Login {
    pub(super) fn identity_changed(&mut self, cx: &mut Context<Self>) {
        self.phone_generation += 1;
        self.captcha_key = None;
        self.cooldown = None;
        self.tick.take();
        if let Some(c) = self.challenge.take() {
            let api = self.api.clone();
            cx.background_executor()
                .spawn(async move {
                    let _ = api.auth("image_captcha_cancel", json!({"challengeId":c.id}));
                })
                .detach();
        }
        cx.notify();
    }
    pub(super) fn input_changed(
        &mut self,
        field: &Entity<InputState>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_phone = *field == self.identity && self.mode != Mode::Password;
        let is_code = *field == self.code;
        if is_phone || is_code {
            let value = field.read(cx).value();
            let limit = if is_code { CODE_LENGTH } else { PHONE_LENGTH };
            let digits: String = value
                .chars()
                .filter(char::is_ascii_digit)
                .take(limit)
                .collect();
            if digits != value.as_ref() {
                field.update(cx, |state, cx| state.set_value(digits, w, cx));
                return;
            }
        }
        if *field == self.identity {
            self.identity_changed(cx);
            if is_phone && !self.code.read(cx).value().is_empty() {
                self.code.update(cx, |state, cx| state.set_value("", w, cx));
            }
        }
        self.error.clear();
        cx.notify();
    }

    pub(super) fn verification_code(&self, w: &Window, cx: &App) -> Div {
        let m = Metrics::new(self.scale.get(), cx);
        let value = self.code.read(cx).value();
        let focused = self.code.read(cx).focus_handle(cx).is_focused(w);
        let mut cells = h_flex().size_full().gap(m.dp(8.));
        for index in 0..CODE_LENGTH {
            let mut cell = h_flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .justify_center()
                .rounded(m.dp(10.))
                .border_1()
                .bg(self.colors.field())
                .border_color(if focused {
                    self.colors.primary.opacity(0.4)
                } else {
                    self.colors.border
                });
            cell = match value.as_bytes().get(index) {
                Some(digit) if digit.is_ascii_digit() => cell
                    .font_family("Consolas")
                    .text_size(m.dp(18.))
                    .child((*digit as char).to_string()),
                _ => cell.child(
                    div()
                        .w(m.dp(6.))
                        .h(m.dp(1.))
                        .bg(self.colors.muted_fg.opacity(0.3)),
                ),
            };
            cells = cells.child(cell);
        }
        let editor = Styled::h(
            m.field(&self.code, "验证码", self.busy)
                .content_type(InputContentType::OneTimeCode),
            m.dp(44.),
        );
        div()
            .relative()
            .w_full()
            .h(m.dp(44.))
            .rounded(m.dp(10.))
            .when(focused, |s| {
                s.shadow(vec![BoxShadow::new(
                    px(0.),
                    px(0.),
                    self.colors.primary.opacity(0.2).into(),
                )
                .spread_radius(m.dp(2.))])
            })
            .child(cells)
            .child(div().absolute().inset_0().opacity(0.).child(editor))
    }
    pub(super) fn inline_error(&self) -> Div {
        let dp = |value| px(value * self.scale.get());
        h_flex()
            .items_start()
            .gap(dp(8.))
            .px(dp(12.))
            .py(dp(10.))
            .border_1()
            .border_color(self.colors.danger().opacity(0.2))
            .bg(self.colors.danger().opacity(0.05))
            .rounded(dp(14.))
            .text_size(dp(12.))
            .line_height(relative(1.625))
            .text_color(self.colors.danger())
            .child(
                gpui_kit::component::Icon::default()
                    .data(include_bytes!("../assets/account/AlertCircle.svg"))
                    .size(dp(14.)),
            )
            .child(div().min_w_0().flex_1().child(text(self.error.clone())))
    }
}
