use super::*;
use gpui_kit::base::motion::Easing;
use std::{cell::Cell, time::Instant};

pub(super) struct Marker {
    pub(super) focus: FocusHandle,
    pub(super) bounds: Cell<Bounds<Pixels>>,
    from: f32,
    to: f32,
    started: Instant,
}
impl Marker {
    pub(super) fn new(
        width: f32,
        scope: (WeakEntity<Workspace>, usize),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let (owner, index) = scope;
        let enter = owner.clone();
        cx.on_focus(&focus, w, move |state, _, cx| {
            let _ = enter.update(cx, |s, cx| {
                s.marker_hover(index, state.bounds.get(), true, cx)
            });
        })
        .detach();
        cx.on_blur(&focus, w, move |state, _, cx| {
            let _ = owner.update(cx, |s, cx| {
                s.marker_hover(index, state.bounds.get(), false, cx)
            });
        })
        .detach();
        Self {
            focus,
            bounds: Cell::new(Bounds::default()),
            from: width,
            to: width,
            started: Instant::now(),
        }
    }
    pub(super) fn width(&mut self, target: f32, w: &mut Window, reduce: bool) -> f32 {
        let elapsed = (self.started.elapsed().as_secs_f32() / 0.150).clamp(0., 1.);
        let value = self.from + (self.to - self.from) * Easing::Ease.sample(elapsed);
        if target != self.to {
            self.from = value;
            self.to = target;
            self.started = Instant::now();
        }
        if reduce || !w.is_visible() {
            self.from = target;
            return target;
        }
        if (value - target).abs() > 0.01 {
            w.request_animation_frame();
            value
        } else {
            target
        }
    }
}

impl Workspace {
    pub(super) fn jump_to_question(&mut self, row: usize, w: &mut Window, cx: &mut Context<Self>) {
        let list = &self.history.layout;
        let source = list.scroll_px_offset_for_scrollbar().y;
        let target = ListOffset {
            item_ix: row,
            offset_in_item: px(0.),
        };
        list.scroll_to(target);
        let end = list.scroll_px_offset_for_scrollbar().y;
        self.history.navigation.generation = self.history.navigation.generation.wrapping_add(1);
        self.history.navigation.update_current(row, false);
        self.reading_history = true;
        if w.is_visible() && !cx.reduce_motion() && (end - source).abs() > px(1.) {
            list.set_offset_from_scrollbar(point(px(0.), source));
            self.animate_nav(
                (row, self.history.navigation.generation),
                (source, end, Instant::now()),
                w,
                cx,
            );
        }
        cx.notify();
    }
    fn animate_nav(
        &self,
        key: (usize, u64),
        frame: (Pixels, Pixels, Instant),
        w: &mut Window,
        cx: &Context<Self>,
    ) {
        let owner = cx.weak_entity();
        let epoch = self.epoch;
        w.on_next_frame(move |w, cx| {
            let _ = owner.update(cx, |s, cx| {
                if s.epoch != epoch
                    || s.history.navigation.generation != key.1
                    || !s.reading_history
                {
                    return;
                }
                let elapsed = (frame.2.elapsed().as_secs_f32() / 0.22).min(1.);
                if elapsed >= 1. || cx.reduce_motion() || !w.is_visible() {
                    s.history.layout.scroll_to(ListOffset {
                        item_ix: key.0,
                        offset_in_item: px(0.),
                    });
                } else {
                    let y = frame.0 + (frame.1 - frame.0) * Easing::Ease.sample(elapsed);
                    s.history.layout.set_offset_from_scrollbar(point(px(0.), y));
                    s.animate_nav(key, frame, w, cx);
                }
                cx.notify();
            });
        });
    }
}
