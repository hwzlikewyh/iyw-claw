use gpui_kit::*;
use std::time::Duration;

const GLYPH: &[u8] = include_bytes!("../assets/sidebar/Loader2.svg");
const MAX_FPS: f32 = 60.;

pub(crate) const SESSION_PERIOD: Duration = Duration::from_secs(1);
pub(crate) const ACTIVITY_PERIOD: Duration = Duration::from_millis(1800);

/// 与旋转指示器一样，由场景时钟驱动透明度，避免每帧重排整行控件。
pub(crate) fn pulse_dot(size: Pixels, color: Hsla) -> Svg {
    const DOT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="8"/></svg>"#;
    svg().data(DOT).size(size).flex_shrink_0().text_color(color)
        .with_timed_transformation(TimedTransformation::new(Duration::from_secs(2))
            .to(Transformation::default().with_alpha(0.5))
            .alternate().with_alpha_easing(gpui_kit::Easing::EaseInOut).with_max_fps(MAX_FPS))
}

pub(crate) fn spinner(size: Pixels, color: Hsla, period: Duration) -> Svg {
    svg()
        .data(GLYPH)
        .size(size)
        .flex_shrink_0()
        .text_color(color)
        .with_timed_transformation(
            TimedTransformation::rotation(period, Transformation::default()).with_max_fps(MAX_FPS),
        )
}
