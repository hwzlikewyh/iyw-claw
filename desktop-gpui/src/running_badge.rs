use gpui_kit::component::ActiveTheme;
use gpui_kit::*;
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

const SIZE: f32 = 14.;
const PERIOD: Duration = Duration::from_secs(1);
const MAX_SAMPLES: f32 = 60.;
const LOADER: &[u8] = include_bytes!("../assets/sidebar/Loader2.svg");

pub struct BadgeClock {
    start: Instant,
    pending: Cell<bool>,
}

impl Default for BadgeClock {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            pending: Cell::new(false),
        }
    }
}

impl BadgeClock {
    fn schedule(self: &Rc<Self>, window: &Window, cx: &App) {
        if self.pending.replace(true) {
            return;
        }
        // 转过一个物理像素再刷新，所有可见的会话徽标共用一次唤醒。
        let samples = (SIZE * window.scale_factor() * std::f32::consts::PI).clamp(1., MAX_SAMPLES);
        let interval = PERIOD.div_f32(samples);
        let clock = self.clone();
        let owner = window.current_view();
        window
            .spawn(cx, async move |cx| {
                cx.background_executor().timer(interval).await;
                clock.pending.set(false);
                let _ = cx.update(|window, cx| {
                    if window.is_visible() && !cx.reduce_motion() {
                        cx.notify(owner);
                    }
                });
            })
            .detach();
    }
}

#[derive(IntoElement)]
pub struct RunningBadge(pub Rc<BadgeClock>);

impl RenderOnce for RunningBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color: Hsla = if cx.theme().is_dark() {
            rgb(0xfbbf24)
        } else {
            rgb(0xd97706)
        }
        .into();
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                if !window.is_visible() || !window.content_mask().bounds.intersects(&bounds) {
                    return;
                }
                let phase = if cx.reduce_motion() {
                    0.
                } else {
                    self.0.schedule(window, cx);
                    (self.0.start.elapsed().as_secs_f64() % PERIOD.as_secs_f64()) as f32
                };
                let center = bounds.center().scale(window.scale_factor());
                let rotation = TransformationMatrix::unit()
                    .translate(center)
                    .rotate(percentage(phase).into())
                    .translate(bounds.center().scale(-window.scale_factor()));
                let _ = window.paint_svg(
                    bounds,
                    "workspace/running.svg".into(),
                    Some(LOADER),
                    rotation,
                    color,
                    cx,
                );
            },
        )
        .size(px(SIZE))
        .flex_shrink_0()
    }
}
