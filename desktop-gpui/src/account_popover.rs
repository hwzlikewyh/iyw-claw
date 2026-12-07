use super::*;
use gpui_kit::base::motion::Easing;
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

const MOTION: Duration = Duration::from_millis(100);
#[derive(Default)]
pub(crate) struct MenuPosition {
    pub anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
    motion: Option<(Instant, f32, bool)>,
    previous_focus: Option<FocusHandle>,
    dialog_focus: Option<FocusHandle>,
}
impl MenuPosition {
    fn frame(&self) -> (f32, bool) {
        let Some((start, from, open)) = self.motion else {
            return (1., false);
        };
        let distance = if open { 1. - from } else { from };
        if distance <= 0. { return (from, false); }
        let t = (start.elapsed().as_secs_f32() / (MOTION.as_secs_f32() * distance)).min(1.);
        let alpha = if open {
            from + (1. - from) * Easing::Ease.sample(t)
        } else {
            from * (1. - Easing::Ease.sample(t))
        };
        (alpha, t < 1.)
    }
}
impl Workspace {
    pub(super) fn toggle_account_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.home.account.menu {
            self.dismiss_account_menu(w, cx);
            return;
        }
        let account = &mut self.home.account;
        let from = if account.position.motion.is_some() {
            account.position.frame().0
        } else {
            0.
        };
        account.menu = true;
        account.position.motion = Some((Instant::now(), from, true));
        account.position.previous_focus = w.focused(cx);
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        account.position.dialog_focus = Some(focus);
        self.show_web_layers(false, cx);
        self.refresh_account(w, cx);
        cx.notify();
    }
    pub(super) fn dismiss_account_menu(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let account = &mut self.home.account;
        if !account.menu {
            return;
        }
        account.menu = false;
        if let Some(f) = account.position.previous_focus.take() {
            w.focus(&f, cx);
        }
        let from = if cx.reduce_motion() { 1. } else { account.position.frame().0 };
        let started = Instant::now();
        account.position.motion = Some((started, from, false));
        let delay = if cx.reduce_motion() {
            Duration::ZERO
        } else {
            MOTION.mul_f32(from)
        };
        cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(delay).await;
            let _ = owner.update(cx, |s, cx| {
                if s.home
                    .account
                    .position
                    .motion
                    .is_some_and(|(time, _, open)| !open && time == started)
                {
                    s.home.account.position.motion = None;
                    s.home.account.position.dialog_focus = None;
                    s.show_web_layers(s.dialog_count == 0, cx);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }
    pub(crate) fn paint_account_menu(&self) -> bool {
        self.home.account.menu || self.home.account.position.motion.is_some()
    }
    pub fn account_menu(&self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let state = &self.home.account;
        let Some(trigger) = state.position.anchor.get() else {
            return div();
        };
        let (alpha, moving) = if cx.reduce_motion() {
            (if state.menu { 1. } else { 0. }, false)
        } else {
            state.position.frame()
        };
        if moving && w.is_visible() {
            w.request_animation_frame();
        }
        let width = 336f32.min((f32::from(w.viewport_size().width) - 16.).max(0.));
        let max_h = (trigger.top() - px(18.)).max(px(64.));
        let panel = self.account_menu_contents(width * (0.95 + 0.05 * alpha), cx);
        let point = point(
            trigger.left(),
            trigger.top() - px(10.) + px(8. * (1. - alpha)),
        );
        let popup = anchored()
            .anchor(Anchor::BottomLeft)
            .position(point)
            .snap_to_window()
            .child(
                div()
                    .id("account-menu-scroll")
                    .max_h(max_h)
                    .overflow_y_scroll()
                    .opacity(alpha)
                    .child(panel),
            );
        let mut layer = div()
            .absolute()
            .inset_0()
            .child(div().absolute().inset_0().occlude().on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| s.dismiss_account_menu(w, cx)),
            ))
            .child(popup);
        if let Some(focus) = &state.position.dialog_focus {
            layer = layer.track_focus(focus).capture_key_down(cx.listener(
                |s, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.key == "escape" {
                        w.prevent_default();
                        cx.stop_propagation();
                        s.dismiss_account_menu(w, cx);
                    }
                },
            ));
        }
        layer
    }
}
