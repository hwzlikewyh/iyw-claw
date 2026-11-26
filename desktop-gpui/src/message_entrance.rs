use gpui_kit::{base::motion::Easing, *};
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(crate) struct Entrance(Cell<Option<Instant>>);
impl Entrance {
    pub fn begin(&self) {
        self.0.set(Some(Instant::now()));
    }
    pub fn render(&self, element: Div, motion: (Duration, f32), w: &mut Window, cx: &App) -> Div {
        let Some(start) = self.0.get() else {
            return element;
        };
        let t = start.elapsed().as_secs_f32() / motion.0.as_secs_f32();
        if t >= 1. || cx.reduce_motion() || !w.is_visible() {
            self.0.set(None);
            return element;
        }
        let phase = Easing::CubicBezier {
            x1: 0.22,
            y1: 1.,
            x2: 0.36,
            y2: 1.,
        }
        .sample(t);
        w.request_animation_frame();
        element
            .relative()
            .top(px(motion.1 * (1. - phase)))
            .opacity(phase)
    }
    pub fn row(&self, element: Div, w: &mut Window, cx: &App) -> Div {
        self.render(element, (Duration::from_millis(140), 2.), w, cx)
    }
}
