use super::*;
use gpui_kit::base::motion::Easing;
use std::{cell::Cell, time::Instant};

const POINTER: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path d="M4 1 Q5 0 6 1 L9 4 Q10 5 9 6 L6 9 Q5 10 4 9 L1 6 Q0 5 1 4Z"/></svg>"#;
const CARD_WIDTH: f32 = 11.;
const CARD_HEIGHT: f32 = 10.;
const OFFSET: f32 = 0.625;
const EDGE: f32 = 0.75;
const ENTER_SECS: f32 = 0.15;

pub(super) struct Bar {
    pub(super) bounds: Cell<Bounds<Pixels>>,
    pub(super) focus: FocusHandle,
}

impl Bar {
    pub(super) fn new(
        (owner, day): (WeakEntity<Usage>, usize),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let enter = owner.clone();
        cx.on_focus(&focus, w, move |bar, _, cx| {
            let _ = enter.update(cx, |s, cx| s.day_hover((day, bar.bounds.get()), true, cx));
        })
        .detach();
        cx.on_blur(&focus, w, move |bar, _, cx| {
            let _ = owner.update(cx, |s, cx| s.day_hover((day, bar.bounds.get()), false, cx));
        })
        .detach();
        Self {
            focus,
            bounds: Default::default(),
        }
    }
}

pub(super) struct Hint {
    index: usize,
    bounds: Bounds<Pixels>,
    opened: Instant,
}

impl Usage {
    pub(super) fn day_hover(
        &mut self,
        (index, bounds): (usize, Bounds<Pixels>),
        over: bool,
        cx: &mut Context<Self>,
    ) {
        if over {
            let opened = self
                .day_hint
                .as_ref()
                .map_or_else(Instant::now, |hint| hint.opened);
            self.day_hint = Some(Hint {
                index,
                bounds,
                opened,
            });
        } else if self
            .day_hint
            .as_ref()
            .is_some_and(|hint| hint.index == index)
        {
            self.day_hint = None;
        } else {
            return;
        }
        cx.notify();
    }

    pub(super) fn day_tooltip(&self, w: &mut Window, cx: &App) -> Option<impl IntoElement> {
        let hint = self.day_hint.as_ref()?;
        let row = self.rows.get(hint.index)?;
        let rem = w.rem_size();
        let margin = rem * EDGE;
        let width = (rem * CARD_WIDTH).min(w.viewport_size().width - margin * 2.);
        let height = rem * CARD_HEIGHT;
        let above = hint.bounds.top() - margin;
        let below = w.viewport_size().height - hint.bounds.bottom() - margin;
        let top = above >= height + rem * OFFSET || above >= below;
        let progress = hint.progress(w, cx);
        let gap = rem * (OFFSET + (1. - progress) * 0.5);
        let y = if top {
            hint.bounds.top() - gap - height
        } else {
            hint.bounds.bottom() + gap
        };
        let x = (hint.bounds.center().x - width * 0.5)
            .max(margin)
            .min(w.viewport_size().width - width - margin);
        let inset = rem * 0.3125;
        let center = (hint.bounds.center().x - x).max(rem).min(width - rem);
        let arrow = div()
            .absolute()
            .left(center - inset)
            .when(top, |v| v.bottom(-inset))
            .when(!top, |v| v.top(-inset))
            .child(
                svg()
                    .data(POINTER)
                    .size(inset * 2.)
                    .text_color(Colors::get(cx).foreground),
            );
        let card = tooltip_body(row, cx)
            .w(width)
            .opacity(progress)
            .child(arrow);
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .position(point(x, y))
                    .snap_to_window_with_margin(margin)
                    .child(card),
            )
            .with_priority(2),
        )
    }
}

impl Hint {
    fn progress(&self, w: &mut Window, cx: &App) -> f32 {
        let t = self.opened.elapsed().as_secs_f32() / ENTER_SECS;
        if t >= 1. || cx.reduce_motion() || !w.is_visible() {
            return 1.;
        }
        w.request_animation_frame();
        Easing::EaseOut.sample(t)
    }
}

fn tooltip_body(row: &Value, cx: &App) -> Stateful<Div> {
    let c = Colors::get(cx);
    let metrics = [
        ("points", points(&row["totalPoints"])),
        ("input", count(&row["input"])),
        ("output", count(&row["output"])),
        ("cacheRead", count(&row["cacheRead"])),
        ("cacheWrite", count(&row["cacheWrite"])),
    ];
    v_flex()
        .id("usage-day-tooltip")
        .role(Role::Tooltip)
        .aria_label(row["date"].as_str().unwrap_or_default().to_owned())
        .relative()
        .p_3()
        .gap_2()
        .bg(c.foreground)
        .text_color(c.background)
        .rounded(rems(1.125))
        .text_xs()
        .line_height(rems(1.))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .child(row["date"].as_str().unwrap_or_default().to_owned()),
        )
        .children(metrics.into_iter().map(|(key, value)| {
            h_flex()
                .w_full()
                .justify_between()
                .gap_5()
                .child(div().min_w_0().truncate().child(label(&["table", key])))
                .child(div().flex_shrink_0().text_right().child(value))
        }))
}
