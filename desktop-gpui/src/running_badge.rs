use gpui_kit::*;
use std::time::Duration;

const GLYPH: &[u8] = include_bytes!("../assets/sidebar/Loader2.svg");
const MAX_FPS: f32 = 60.;

pub(crate) const SESSION_PERIOD: Duration = Duration::from_secs(1);
pub(crate) const ACTIVITY_PERIOD: Duration = Duration::from_millis(1800);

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
