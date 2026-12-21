use gpui_kit::component::ActiveTheme;
use gpui_kit::*;
use std::{cell::Cell, rc::Rc, time::Instant};

const RADIUS: f32 = 12.0;
const STROKE: f32 = 2.0;
const INSET: f32 = STROKE / 2.0;
const SPEED: f32 = 240.0;
const MARKER: f32 = 56.0;
const SLICES: usize = 24;

#[derive(Default, Clone, Copy)]
struct Playback {
    phase: f32,
    last: Option<Instant>,
}

pub struct ActivityBorder {
    clock: Rc<Cell<Playback>>,
    _visibility: Subscription,
}

impl ActivityBorder {
    pub fn new(window: &Window, cx: &Context<Self>) -> Self {
        let clock = Rc::new(Cell::new(Playback::default()));
        let tracking = clock.clone();
        let view = cx.weak_entity();
        let visibility = window.observe_window_visibility(move |state, _, cx| {
            let current = tracking.get();
            tracking.set(Playback {
                last: None,
                ..current
            });
            if state.is_visible() {
                let _ = view.update(cx, |_, cx| cx.notify());
            }
        });
        Self {
            clock,
            _visibility: visibility,
        }
    }
}

struct Track {
    width: f32,
    height: f32,
    radius: f32,
    perimeter: f32,
}

impl Track {
    fn from_bounds(bounds: Bounds<Pixels>) -> Option<Self> {
        let width = f32::from(bounds.size.width) - STROKE;
        let height = f32::from(bounds.size.height) - STROKE;
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let radius = RADIUS.min(width / 2.0).min(height / 2.0);
        let perimeter = 2.0 * (width + height - 4.0 * radius) + std::f32::consts::TAU * radius;
        Some(Self {
            width,
            height,
            radius,
            perimeter,
        })
    }

    fn point(&self, distance: f32, origin: Point<Pixels>) -> Point<Pixels> {
        let radius = self.radius;
        let horizontal = self.width - 2.0 * radius;
        let vertical = self.height - 2.0 * radius;
        let arc = std::f32::consts::FRAC_PI_2 * radius;
        let mut offset = distance.rem_euclid(self.perimeter);
        let corners = [
            (self.width - radius, radius),
            (self.width - radius, self.height - radius),
            (radius, self.height - radius),
            (radius, radius),
        ];
        let starts = [
            (radius, 0.0),
            (self.width, radius),
            (self.width - radius, self.height),
            (0.0, self.height - radius),
        ];
        let directions = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
        for side in 0..4 {
            let straight = if side % 2 == 0 { horizontal } else { vertical };
            if offset < straight {
                let (left, top) = starts[side];
                let (dx, dy) = directions[side];
                return origin
                    + point(
                        px(INSET + left + dx * offset),
                        px(INSET + top + dy * offset),
                    );
            }
            offset -= straight;
            if offset <= arc {
                let angle = (side as f32 - 1.0) * std::f32::consts::FRAC_PI_2 + offset / radius;
                let (left, top) = corners[side];
                return origin
                    + point(
                        px(INSET + left + angle.cos() * radius),
                        px(INSET + top + angle.sin() * radius),
                    );
            }
            offset -= arc;
        }
        origin + point(px(INSET + radius), px(INSET))
    }

    fn paint_marker(&self, phase: f32, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
        let step = MARKER / SLICES as f32;
        let start = self.perimeter * phase - MARKER / 2.0;
        let mut previous = self.point(start, bounds.origin);
        for slice in 0..SLICES {
            let position = (slice as f32 + 0.5) / SLICES as f32;
            let alpha = (position / 0.45).min((1.0 - position) / 0.1).min(1.0);
            let next = self.point(start + step * (slice + 1) as f32, bounds.origin);
            let mut stroke = PathBuilder::stroke(px(STROKE));
            stroke.move_to(previous);
            stroke.line_to(next);
            if let Ok(path) = stroke.build() {
                window.paint_path(path, color.opacity(alpha));
            }
            previous = next;
        }
    }
}

impl Render for ActivityBorder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clock = self.clock.clone();
        let color = cx.theme().primary;
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                if !window.is_visible() || !window.content_mask().bounds.intersects(&bounds) {
                    let mut state = clock.get();
                    state.last = None;
                    clock.set(state);
                    return;
                }
                let Some(track) = Track::from_bounds(bounds) else {
                    return;
                };
                let moving = crate::control_motion::decorative_motion(window, cx);
                let opacity = if cx.reduce_motion() { 0.35 } else { 0.12 };
                window.paint_quad(
                    outline(bounds, color.opacity(opacity), BorderStyle::Solid)
                        .corner_radii(px(RADIUS))
                        .border_widths(px(STROKE)),
                );
                let mut state = clock.get();
                if moving {
                    let now = Instant::now();
                    if let Some(last) = state.last {
                        state.phase = (state.phase
                            + now.duration_since(last).as_secs_f32() * SPEED / track.perimeter)
                            .fract();
                    }
                    state.last = Some(now);
                    track.paint_marker(state.phase, bounds, color, window);
                    window.request_animation_frame();
                } else {
                    state.last = None;
                }
                clock.set(state);
            },
        )
        .absolute()
        .inset_0()
    }
}
