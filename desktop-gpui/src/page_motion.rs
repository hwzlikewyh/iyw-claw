use gpui_kit::{base::motion::Easing, *};
use std::time::{Duration, Instant};

const DURATION: Duration = Duration::from_millis(150);
const TRAVEL: f32 = 4.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkspacePage {
    Bot(Option<i32>),
    Chat(Option<i32>),
    Native(EntityId),
    Web,
}

pub(crate) struct PageMotion<K> {
    current: Option<K>,
    entrance: Option<(Instant, f32)>,
}

impl<K> Default for PageMotion<K> {
    fn default() -> Self {
        Self { current: None, entrance: None }
    }
}

impl<K: PartialEq> PageMotion<K> {
    pub(crate) fn sample(&mut self, key: K, enabled: bool, w: &Window) -> f32 {
        let now = Instant::now();
        if self.current.as_ref() != Some(&key) {
            // 快速切页从当前透明度衔接，避免每次回到全透明。
            let from = self.entrance.map_or(0., |start| opacity(start, now));
            self.entrance = (self.current.is_some() && from < 1.).then_some((now, from));
            self.current = Some(key);
        }
        let alpha = self.entrance.map_or(1., |start| opacity(start, now));
        if enabled && w.is_visible() && alpha < 1. {
            w.request_animation_frame();
            return alpha;
        }
        self.entrance = None;
        1.
    }
}

fn opacity((start, from): (Instant, f32), now: Instant) -> f32 {
    let remaining = 1. - from;
    let t = now.duration_since(start).as_secs_f32() / (DURATION.as_secs_f32() * remaining);
    if t >= 1. { 1. } else { from + remaining * Easing::EaseOut.sample(t) }
}

pub(crate) fn present(element: Div, opacity: f32) -> Div {
    if opacity >= 1. { return element; }
    element.relative().top(px(TRAVEL * (1. - opacity))).opacity(opacity)
}

pub(crate) fn drawer(open: bool, narrow: bool, w: &mut Window, cx: &mut App)
    -> gpui_kit::base::motion::PresenceSample {
    use gpui_kit::base::motion::{Presence, Transition};
    let duration = if narrow && w.is_visible() && !cx.reduce_motion() { Duration::from_millis(200) } else { Duration::ZERO };
    Presence::new("sidebar-drawer-motion", narrow && open)
        .transition(Transition::new(duration).ease(|t| Easing::EaseInOut.sample(t)))
        .sample(w, cx)
}
