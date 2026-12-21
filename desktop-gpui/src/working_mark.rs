use gpui_kit::base::motion::Easing;
use gpui_kit::component::{h_flex, ActiveTheme};
use gpui_kit::*;
use serde_json::Value;
use std::{cell::Cell, rc::Rc, time::Instant};

const WAVE_SECONDS: f32 = 1.15;
const DELAY_SECONDS: f32 = 0.17;

pub fn phase(snapshot: &Value) -> String {
    if snapshot["activity"]["retrying_since"].is_string() {
        return "正在重试".into();
    }
    if let Some(tool) = snapshot["active_tool_calls"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .find(|t| matches!(t["status"].as_str(), Some("pending" | "in_progress")))
    {
        let label = tool["label"].as_str().unwrap_or("调用工具");
        return if tool["status"] == "pending" {
            format!("正在调用工具：{label}")
        } else {
            format!("工具执行中：{label}")
        };
    }
    match snapshot["live_message"]["content"]
        .as_array()
        .and_then(|s| s.last())
        .and_then(|s| s["kind"].as_str())
    {
        Some("thinking" | "plan") => "正在思考",
        Some("text") => "正在整理回复",
        _ => "等待模型响应",
    }
    .into()
}

#[derive(Default)]
struct Clock {
    elapsed: f32,
    last: Option<Instant>,
}

struct WorkingMark {
    clock: Rc<Cell<Clock>>,
    _visibility: Subscription,
}

impl WorkingMark {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let clock = Rc::new(Cell::new(Clock::default()));
        let tracking = Rc::clone(&clock);
        let view = cx.weak_entity();
        let visibility = window.observe_window_visibility(move |visibility, _, cx| {
            let mut sample = tracking.take();
            sample.last = None;
            tracking.set(sample);
            if visibility.is_visible() {
                let _ = view.update(cx, |_, cx| cx.notify());
            }
        });
        Self {
            clock,
            _visibility: visibility,
        }
    }
}

impl Render for WorkingMark {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let clock = Rc::clone(&self.clock);
        let color = cx.theme().primary;
        canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                let mut time = clock.take();
                if !window.content_mask().bounds.intersects(&bounds) || !window.is_visible() {
                    time.last = None;
                    clock.set(time);
                    return;
                }
                let moving = crate::control_motion::decorative_motion(window, cx);
                let now = Instant::now();
                if let Some(last) = time.last.filter(|_| moving) {
                    time.elapsed += now.duration_since(last).as_secs_f32();
                }
                // 一整轮之后只保留相位，避免长任务累积浮点误差。
                if time.elapsed > WAVE_SECONDS * 2. {
                    time.elapsed -= WAVE_SECONDS * ((time.elapsed / WAVE_SECONDS).floor() - 1.);
                }
                time.last = moving.then_some(now);
                for (index, full_height) in [12., 16., 12.].into_iter().enumerate() {
                    let t = time.elapsed - DELAY_SECONDS * index as f32;
                    let level = if moving && t >= 0. {
                        let phase = (t / WAVE_SECONDS).fract();
                        Easing::EaseInOut.sample(1. - (phase * 2. - 1.).abs())
                    } else {
                        1.
                    };
                    let height = px(full_height * (0.4 + level * 0.6));
                    let bar = Bounds::new(
                        point(
                            bounds.center().x + px(-7.5 + 6. * index as f32),
                            bounds.center().y - height / 2.,
                        ),
                        size(px(3.), height),
                    );
                    window.paint_quad(
                        fill(bar, color.opacity(0.55 + level * 0.45)).corner_radii(px(3.)),
                    );
                }
                clock.set(time);
                if moving {
                    window.request_animation_frame();
                }
            },
        )
        .w(px(18.))
        .h(px(20.))
        .flex_shrink_0()
    }
}

pub fn identity(agent: &str, cx: &App) -> Div {
    let colors = crate::appearance::Colors::get(cx);
    let glyph = crate::agent_glyph::image(agent)
        .map(|image| img(image).size(px(20.)).into_any_element())
        .unwrap_or_else(|| {
            div()
                .text_xs()
                .child(agent.chars().next().unwrap_or('?').to_string())
                .into_any_element()
        });
    h_flex()
        .gap_2()
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(
            h_flex()
                .justify_center()
                .size(px(24.))
                .rounded_full()
                .bg(colors.muted)
                .child(glyph),
        )
        .child(crate::dialog_controls::text("原助理"))
}

pub fn header((agent, activity): (&str, &Entity<crate::composer_activity::Activity>), window: &mut Window, cx: &mut App) -> Div {
    let activity = activity.clone();
    let detail = window.use_keyed_state(("assistant-activity", activity.entity_id()), cx, move |_, cx| {
        cx.observe(&activity, |_, _, cx| cx.notify()).detach();
        ActivityDetail(activity)
    });
    let mark = window.use_keyed_state("work-wave", cx, WorkingMark::new);
    h_flex()
        .min_w_0()
        .gap_2()
        .child(identity(agent, cx))
        .child(mark)
        .items_start()
        .child(detail)
}

struct ActivityDetail(Entity<crate::composer_activity::Activity>);

impl Render for ActivityDetail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0.read(cx).assistant_detail(cx)
    }
}
