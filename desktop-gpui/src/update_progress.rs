use super::*;
use crate::{appearance::Colors, dialog_controls::Metrics};
use gpui_kit::component::{h_flex, v_flex};

const DOWNLOAD_PERCENT: f32 = 40.;
const VERIFY_PERCENT: f32 = 45.;
const INSTALL_PERCENT: f32 = 50.;
const RATE: f32 = 18.;
const MAX_FRAME: Duration = Duration::from_millis(50);

#[derive(Default)]
pub(super) struct Progress {
    pub downloaded: u32,
    pub visible: f32,
    last: Option<Instant>,
}

fn heading(value: f32, m: &Metrics, c: Colors) -> Div {
    h_flex()
        .justify_between()
        .gap_4()
        .items_baseline()
        .child(
            div()
                .text_size(m.dp(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(message("updating")),
        )
        .child(
            h_flex()
                .flex_shrink_0()
                .items_baseline()
                .gap_0p5()
                .child(
                    div()
                        .text_size(m.dp(36.))
                        .line_height(m.dp(36.))
                        .child((value as u32).to_string()),
                )
                .child(div().text_base().text_color(c.muted_fg).child("%")),
        )
}

fn bar(value: f32, m: &Metrics, c: Colors) -> impl IntoElement {
    div()
        .id("update-progress")
        .role(Role::ProgressIndicator)
        .aria_label(format!("{} {}%", message("updating"), value as u32))
        .h(m.dp(10.))
        .w_full()
        .rounded_full()
        .overflow_hidden()
        .bg(if c.dark {
            rgb(0x393d49).into()
        } else {
            c.muted
        })
        .child(
            div()
                .rounded_full()
                .h_full()
                .w(relative(value / 100.))
                .bg(rgb(if c.dark { 0x95adff } else { 0x526cc7 })),
        )
}

impl UpdateCheck {
    fn progress_sample(&mut self, w: &mut Window, cx: &Context<Self>) -> f32 {
        let goal = match self.status {
            Phase::Installing => INSTALL_PERCENT,
            Phase::Verifying => VERIFY_PERCENT,
            _ => (self.progress.downloaded.min(100) as f32 / 100.) * DOWNLOAD_PERCENT,
        };
        let now = Instant::now();
        let elapsed = self
            .progress
            .last
            .replace(now)
            .map_or(MAX_FRAME, |previous| {
                now.saturating_duration_since(previous).min(MAX_FRAME)
            });
        let value = if crate::control_motion::decorative_motion(w, cx) {
            (self.progress.visible + elapsed.as_secs_f32() * RATE).min(goal)
        } else {
            goal
        };
        let value = self.progress.visible.max(value);
        self.progress.visible = value;
        if value < goal {
            w.request_animation_frame();
        }
        value
    }

    pub(super) fn progress_body(&mut self, w: &mut Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let m = Metrics::new(self.scale.get(), cx);
        let value = self.progress_sample(w, cx);
        v_flex()
            .w_full()
            .gap(m.dp(20.))
            .py(m.dp(32.))
            .px(m.dp(if w.viewport_size().width < px(640.) {
                24.
            } else {
                32.
            }))
            .font(crate::dialog_controls::font())
            .child(heading(value, &m, c))
            .child(bar(value, &m, c))
    }
}
