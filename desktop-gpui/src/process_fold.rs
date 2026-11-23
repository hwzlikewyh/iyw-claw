use gpui_kit::base::{motion::Easing, Collapsible};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::*;
use std::time::Instant;

const OPEN_MS: f32 = 240.;
const CLOSE_MS: f32 = 180.;
const FADE_MS: f32 = 140.;

pub struct Fold {
    pub open: bool,
    pub height: f32,
    alpha: f32,
    start: Option<(Instant, f32, f32)>,
}

impl Fold {
    pub fn new(open: bool) -> Self {
        let value = if open { 1. } else { 0. };
        Self {
            open,
            height: value,
            alpha: value,
            start: None,
        }
    }
    pub fn toggle(&mut self) {
        self.sample(false);
        self.open = !self.open;
        self.start = Some((Instant::now(), self.height, self.alpha));
    }
    pub fn sample(&mut self, immediate: bool) -> bool {
        let Some((start, height, alpha)) = self.start else {
            return false;
        };
        let end = if self.open { 1. } else { 0. };
        let elapsed = start.elapsed().as_secs_f32() * 1000.;
        let blend = |from: f32, ms: f32, curve: Easing| {
            let distance = (end - from).abs();
            if immediate || elapsed >= ms * distance || distance == 0. {
                end
            } else {
                from + (end - from) * curve.sample(elapsed / (ms * distance))
            }
        };
        let curve = Easing::CubicBezier {
            x1: 0.22,
            y1: 1.,
            x2: 0.36,
            y2: 1.,
        };
        self.height = blend(height, if self.open { OPEN_MS } else { CLOSE_MS }, curve);
        self.alpha = blend(alpha, FADE_MS, Easing::Ease);
        if self.height == end && self.alpha == end {
            self.start = None;
        }
        self.start.is_some()
    }
    pub fn arrow(&self, size: f32) -> Icon {
        Icon::new(IconName::ChevronRight)
            .size(px(size))
            .transform(Transformation::rotate(percentage(if self.open {
                0.25
            } else {
                0.
            })))
    }
    pub fn content(&self, id: impl Into<ElementId>, child: Div) -> AnyElement {
        if self.height <= 0. && !self.open {
            return div().into_any_element();
        }
        Collapsible::new()
            .open(self.open)
            .reveal(id, self.height)
            .content(child.opacity(self.alpha))
            .into_any_element()
    }
}
