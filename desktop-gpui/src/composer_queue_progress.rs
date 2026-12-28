use super::{
    store::{Entry, Phase},
    *,
};
use gpui_kit::component::tooltip::Tooltip;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SECOND: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, IntoElement)]
pub(super) struct Progress {
    stage: &'static str,
    queued_at: u64,
}

impl Workspace {
    pub(super) fn queue_progress(&self, entry: &Entry) -> Option<Progress> {
        let stage = match entry.phase {
            Phase::Blocked => return None,
            Phase::Sending => "发送中",
            _ if self.controls.saving.is_some() || self.controls.routes.saving => {
                "设置生效后自动发送"
            }
            Phase::Waiting => "模型确认后自动发送",
            _ if self.failure.disconnected || self.connection.is_none() => "连接后自动发送",
            Phase::Preparing(_) => "模型确认后自动发送",
            Phase::Ready => "会话就绪后自动发送",
        };
        Some(Progress {
            stage,
            queued_at: entry.queued_at,
        })
    }
}

impl RenderOnce for Progress {
    fn render(self, w: &mut Window, cx: &mut App) -> impl IntoElement {
        let stage = self.stage;
        // 只让计时文字订阅时钟。队首移出视图时随元素释放计时任务。
        let clock = w.use_keyed_state(("queue-time", self.queued_at), cx, |_, cx| {
            cx.new(|_| Clock {
                queued_at: self.queued_at,
                tick: None,
            })
        });
        h_flex()
            .id("queue-progress")
            .role(Role::Status)
            .aria_label(stage)
            .tooltip(move |w, cx| Tooltip::new(stage).build(w, cx))
            .max_w(relative(0.5))
            .min_w_0()
            .gap_1()
            .text_color(Colors::get(cx).muted_fg)
            .child(Icon::from(IconName::Clock3).size_3().flex_shrink_0())
            .child(div().min_w_0().truncate().child(stage))
            .child(clock.read(cx).clone())
    }
}

struct Clock {
    queued_at: u64,
    tick: Option<Task<()>>,
}

impl Render for Clock {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let age = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .saturating_sub(Duration::from_millis(self.queued_at));
        if w.is_visible() && self.tick.is_none() {
            let wait = SECOND - Duration::from_nanos(u64::from(age.subsec_nanos()));
            self.tick = Some(cx.spawn(async move |clock, cx| {
                cx.background_executor().timer(wait).await;
                let _ = clock.update(cx, |clock, cx| {
                    clock.tick = None;
                    cx.notify();
                });
            }));
        }
        div()
            .whitespace_nowrap()
            .flex_shrink_0()
            .when(age >= SECOND, |label| {
                label.child(crate::composer_activity::elapsed_label(age))
            })
    }
}
