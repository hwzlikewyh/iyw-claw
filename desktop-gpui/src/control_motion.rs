use gpui_kit::{
    base::{motion::{transition, Easing, Transition}, Button},
    *,
};
use std::time::Duration;

const HOVER: Duration = Duration::from_millis(150);
const OPEN: Duration = Duration::from_millis(100);
const OFFSET: f32 = 3.;
const FALLBACK_HZ: f64 = 60.;
const TEXT_HZ: f64 = 30.;
const BACKGROUND_HZ: f64 = 15.;

// 按显示器周期的整数倍分批。鼠标、滚动、切页与收展仍逐帧跟随窗口。
fn cadence(w: &Window, cx: &App, hz: f64) -> Duration {
    let screen = w.refresh_interval(cx)
        .filter(|v| !v.is_zero() && *v <= Duration::from_millis(100))
        .unwrap_or_else(|| Duration::from_secs_f64(1. / FALLBACK_HZ));
    let target = if w.is_window_active() { hz } else { BACKGROUND_HZ };
    let ticks = (1. / (target * screen.as_secs_f64())).round().max(1.);
    screen * ticks as u32
}

// 后台仍接收真实进度，纯装饰动效只在前台窗口持续提交画面。
pub(crate) fn decorative_motion(w: &Window, cx: &App) -> bool {
    w.is_visible() && w.is_window_active() && !cx.reduce_motion()
}

pub(crate) fn text_rate(w: &Window, cx: &App) -> f32 {
    cadence(w, cx, TEXT_HZ).as_secs_f32().recip()
}

pub(crate) fn stream_interval(w: &Window, cx: &App) -> Duration {
    cadence(w, cx, FALLBACK_HZ)
}

pub(crate) fn track_display(w: &Window, cx: &App) -> std::rc::Rc<std::cell::Cell<Duration>> {
    let rate = std::rc::Rc::new(std::cell::Cell::new(stream_interval(w, cx)));
    let current = std::rc::Rc::downgrade(&rate);
    w.observe_window_display(move |w, cx| {
        if let Some(rate) = current.upgrade() {
            rate.set(stream_interval(w, cx));
            w.refresh();
        }
    }).detach();
    rate
}

#[derive(IntoElement)]
struct Rollover {
    button: Button,
    rest: Hsla,
    hover: Hsla,
}

pub(crate) fn tint(button: Button, rest: Hsla, hover: Hsla) -> impl IntoElement {
    Rollover { button, rest, hover }
}

impl RenderOnce for Rollover {
    fn render(mut self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { rest, hover, .. } = self;
        if cx.reduce_motion() || !w.is_visible() || self.button.is_disabled() {
            return self.button.bg(rest).hover(move |s| s.bg(hover));
        }
        let Some(id) = self.button.interactivity().element_id.clone() else {
            return self.button.bg(rest).hover(move |s| s.bg(hover));
        };
        let state = w.use_keyed_state(SharedString::from(format!("hover:{id}")), cx, |_, _| false);
        let target = if *state.read(cx) { 1_f32 } else { 0. };
        let curve = Transition::new(HOVER).ease(|t| Easing::EaseOut.sample(t));
        let t = transition(SharedString::from(format!("tint:{id}")), target, curve, w, cx);
        let parent = w.current_view();
        let color = rest.blend(hover.opacity(t));
        self.button.bg(color).hover(move |s| s.bg(color))
            .on_hover(move |over, _, cx| {
                if state.read(cx) != over {
                    state.update(cx, |value, _| *value = *over);
                    cx.notify(parent);
                }
            })
    }
}

pub(crate) fn arrow(id: SharedString, expanded: bool, w: &mut Window, cx: &mut App) -> f32 {
    let duration = if w.is_visible() { HOVER } else { Duration::ZERO };
    let curve = Transition::new(duration).ease(|t| Easing::EaseOut.sample(t));
    transition(id, if expanded { 0.5 } else { 0. }, curve, w, cx)
}

pub(crate) fn reveal(panel: Div, w: &Window, cx: &App) -> AnyElement {
    if cx.reduce_motion() || !w.is_visible() {
        return panel.into_any_element();
    }
    panel.with_animation("panel-open", Animation::new(OPEN), |v, t| {
        let progress = Easing::EaseOut.sample(t);
        v.relative().top(px(-OFFSET * (1. - progress))).opacity(progress)
    }).into_any_element()
}
