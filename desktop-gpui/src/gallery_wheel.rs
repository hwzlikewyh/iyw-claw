use gpui_kit::{px, ScrollEvent};
use std::time::{Duration, Instant};

const WHEEL_THRESHOLD: f32 = 40.;
const WHEEL_COOLDOWN: Duration = Duration::from_millis(250);
const LINE_PIXELS: f32 = 16.;

#[derive(Default)]
pub(crate) struct GalleryWheel {
    last_wheel: Option<Instant>,
    last_switch: Option<Instant>,
    delta: f32,
}

impl GalleryWheel {
    // None 交还外层，零表示手势还未达到翻页阈值或仍处于冷却期。
    pub(crate) fn direction(&mut self, event: &ScrollEvent) -> Option<isize> {
        if event.modifiers.control || event.modifiers.platform || event.modifiers.alt {
            return None;
        }
        let pixels = event.delta.pixel_delta(px(LINE_PIXELS));
        let delta = -f32::from(if pixels.x.abs() > pixels.y.abs() {
            pixels.x
        } else {
            pixels.y
        });
        if delta == 0. {
            return None;
        }
        let now = Instant::now();
        if self
            .last_wheel
            .is_none_or(|last| now.duration_since(last) > WHEEL_COOLDOWN)
            || self.delta * delta < 0.
        {
            self.delta = 0.;
        }
        self.last_wheel = Some(now);
        if self
            .last_switch
            .is_some_and(|last| now.duration_since(last) < WHEEL_COOLDOWN)
        {
            return Some(0);
        }
        self.delta += delta;
        if self.delta.abs() < WHEEL_THRESHOLD {
            return Some(0);
        }
        self.delta = 0.;
        self.last_switch = Some(now);
        Some(if delta > 0. { 1 } else { -1 })
    }
}
