use crate::appearance::Colors;
use gpui_kit::{assets::IconName, base::Button, component::{h_flex, Icon}, *};

pub(crate) fn action((id, label, icon): (&'static str, &'static str, IconName), cx: &App) -> Button {
    Colors::get(cx).button(id, label, Icon::from(icon).size_4())
        .size_8().rounded_full()
        .styles(|s| s.disabled(|v| v.opacity(0.4)))
}

const STEP: f32 = 0.25;
const MIN: f32 = 0.5;
const MAX: f32 = 3.0;

pub(crate) fn controls<T: 'static>(zoom: f32, change: fn(&mut T, f32), cx: &Context<T>) -> Div {
    let button = |id: &'static str, (name, icon): (&'static str, IconName), target: f32| {
        action((id, name, icon), cx)
            .disabled(!(MIN..=MAX).contains(&target))
            .on_click(cx.listener(move |s, _, _, cx| {
                change(s, target);
                cx.notify();
            }))
    };
    h_flex()
        .gap_1()
        .child(button("preview-minus", ("缩小", IconName::Minus), zoom - STEP))
        .child(
            div()
                .w_12()
                .text_center()
                .text_xs()
                .text_color(Colors::get(cx).muted_fg)
                .child(format!("{:.0}%", zoom * 100.)),
        )
        .child(button("preview-plus", ("放大", IconName::Plus), zoom + STEP))
        .child(button("preview-reset", ("重置缩放", IconName::RotateCcw), 1.))
}
