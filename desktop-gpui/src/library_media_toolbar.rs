use super::*;
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button as Trigger, ButtonVariants},
        Icon, Sizable,
    },
};
#[path = "library_media_speed.rs"]
mod speed;
const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 3.;
const ZOOM_STEP: f64 = 0.25;
const SPEEDS: [f64; 5] = [0.5, 1., 1.25, 1.5, 2.];
impl Document {
    fn zoom_to(&mut self, zoom: f64, cx: &mut Context<Self>) {
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.media_settings(cx);
    }
    pub(super) fn media_toolbar(&self, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        h_flex()
            .min_h(px(40.))
            .py_1()
            .px_2()
            .pr(px(40.))
            .flex_shrink_0()
            .gap_1()
            .flex_wrap()
            .border_b_1()
            .border_color(c.border)
            .child(
                control("media-zoom-out", "缩小", IconName::Minus, cx)
                    .disabled(self.zoom <= MIN_ZOOM)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.zoom_to(s.zoom - ZOOM_STEP, cx);
                    })),
            )
            .child(
                div()
                    .w(px(48.))
                    .text_center()
                    .text_xs()
                    .child(text(format!("{:.0}%", self.zoom * 100.))),
            )
            .child(
                control("media-zoom-in", "放大", IconName::Plus, cx)
                    .disabled(self.zoom >= MAX_ZOOM)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.zoom_to(s.zoom + ZOOM_STEP, cx);
                    })),
            )
            .child(
                control("media-zoom-reset", "重置缩放", IconName::RotateCcw, cx).on_click(
                    cx.listener(|s, _, _, cx| {
                        s.zoom_to(1., cx);
                    }),
                ),
            )
            .child(
                div()
                    .pl_2()
                    .border_l_1()
                    .border_color(c.border)
                    .child(self.speed_picker(cx)),
            )
    }
    pub(super) fn is_pdf(&self) -> bool {
        #[cfg(target_os = "windows")]
        if matches!(self.body, Body::Pdf(_)) {
            return true;
        }
        false
    }
}
fn control(id: &'static str, label: &'static str, icon: IconName, cx: &App) -> Button {
    let c = Colors::get(cx);
    Button::new(id)
        .accessibility_label(label)
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .text_color(c.muted_fg)
        .hover(move |s| s.bg(c.muted))
        .styles(|s| s.disabled(|v| v.opacity(0.4)))
        .child(Icon::from(icon).size(px(16.)))
}
