use super::*;
use crate::{appearance::Colors, dialog_controls::Metrics};
use gpui_kit::{
    assets::IconName,
    component::{h_flex, v_flex, Icon},
    prelude::FluentBuilder,
};

const RECHECK_CLOCK: Duration = Duration::from_secs(60);
const WIDE: f32 = 640.;

impl UpdateCheck {
    fn required_delay(&self) -> Option<Duration> {
        let release = self.release.as_ref().filter(|r| r.required())?;
        let delay = release
            .metadata
            .enforce_after
            .as_deref()
            .and_then(|raw| chrono::DateTime::parse_from_rfc3339(raw).ok())
            .and_then(|at| at.signed_duration_since(chrono::Utc::now()).to_std().ok());
        Some(delay.unwrap_or_default())
    }

    pub(super) fn deadline_hint(&self) -> String {
        self.release
            .as_ref()
            .and_then(|release| release.metadata.enforce_after.as_deref())
            .and_then(|date| crate::relative_time::local_date_text(date, "%Y-%m-%d %H:%M"))
            .map_or_else(
                || message("requiredUpdateHint").to_owned(),
                |time| message("requiredUpdateDeadline").replace("{time}", &time),
            )
    }

    pub(super) fn closable(&self, cx: &App) -> bool {
        if matches!(self.status, Phase::Preparing | Phase::Installing) {
            return false;
        }
        // 等待任务时保留处理草稿、交互确认与取消等待的入口。
        !self.enforced
            || matches!(
                self.status,
                Phase::Waiting | Phase::Launched | Phase::Failed
            )
            || self.safety(Intent::Manual, cx).is_some()
    }

    pub(super) fn layout(&self) -> DialogLayout {
        if self.progress_visible() {
            DialogLayout::UpdateProgress
        } else if self.enforced
            && !matches!(self.status, Phase::Waiting | Phase::Launched)
            && self.recovery_error.is_none()
        {
            DialogLayout::UpdateRequired
        } else {
            DialogLayout::Update
        }
    }

    pub(super) fn arm_required(&mut self, cx: &mut Context<Self>) {
        self.required_timer = None;
        self.enforced = false;
        if !self.managed_install() || !self.can_download() || self.required_delay().is_none() {
            return;
        }
        let Some(window) = self.window else { return };
        let Some(owner) = self.owner.clone() else {
            return;
        };
        self.required_timer = Some(cx.spawn(async move |panel, cx| {
            loop {
                let Ok(Some(delay)) = panel.update(cx, |s, _| s.required_delay()) else {
                    return;
                };
                if delay.is_zero() {
                    break;
                }
                cx.background_executor()
                    .timer(delay.min(RECHECK_CLOCK))
                    .await;
            }
            let _ = window.update(cx, |_, w, cx| {
                let _ = panel.update(cx, |s, cx| {
                    s.enforced = true;
                    s.transition(s.status, cx);
                });
                let _ = owner.update(cx, |s, cx| s.show_required_update(w, cx));
            });
        }));
    }

    pub(super) fn required_view(&self, w: &Window, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let m = Metrics::new(self.scale.get(), cx);
        let narrow = w.viewport_size().width < px(WIDE);
        let header = if narrow {
            v_flex().items_center().gap(m.dp(6.))
        } else {
            h_flex().items_start().gap(m.dp(24.))
        };
        let footer = h_flex().justify_end().child(
            self.action(&m, cx)
                .min_h(m.dp(36.))
                .max_w_full()
                .when(narrow, |a| a.w_full()),
        );
        v_flex()
            .relative()
            .min_w_0()
            .w_full()
            .gap(m.dp(24.))
            .p(m.dp(24.))
            .font(crate::dialog_controls::font())
            .text_color(c.foreground)
            .child(
                header
                    .child(self.media(&m, c))
                    .child(self.description((&m, c), narrow)),
            )
            .child(footer)
            .when(self.closable(cx), |v| v.child(m.close()))
    }

    fn media(&self, m: &Metrics, c: Colors) -> Div {
        let glyph = if self.checking() || self.recovering {
            crate::running_badge::spinner(m.dp(32.), c.muted_fg, Duration::from_secs(1))
                .into_any_element()
        } else {
            Icon::from(IconName::ShieldAlert)
                .size(m.dp(32.))
                .text_color(c.danger())
                .into_any_element()
        };
        h_flex()
            .size(m.dp(64.))
            .mb(m.dp(8.))
            .flex_shrink_0()
            .rounded_full()
            .justify_center()
            .bg(c.muted)
            .child(glyph)
    }

    fn description(&self, (m, c): (&Metrics, Colors), narrow: bool) -> Div {
        let description = self.error.clone().unwrap_or_else(|| self.deadline_hint());
        v_flex()
            .min_w_0()
            .gap(m.dp(6.))
            .when(narrow, |v| v.text_center().items_center())
            .when(!narrow, |v| v.flex_1())
            .child(
                div()
                    .text_size(m.dp(18.))
                    .line_height(m.dp(28.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(message("requiredUpdate")),
            )
            .child(
                div()
                    .text_size(m.dp(14.))
                    .line_height(m.dp(20.))
                    .text_color(c.muted_fg)
                    .child(description),
            )
    }
}

impl Workspace {
    pub(crate) fn show_required_update(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog_count != 0 || !w.is_visible() {
            return;
        }
        let Some(panel) = &self.update_check else {
            return;
        };
        let update = panel.read(cx);
        if update.enforced
            && update.modal.is_none()
            && !matches!(
                update.status,
                Phase::Failed | Phase::Waiting | Phase::Launched
            )
        {
            self.check_update_dialog(w, cx);
        }
    }
}
