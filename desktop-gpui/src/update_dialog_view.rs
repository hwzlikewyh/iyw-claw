use super::*;
use crate::{appearance::Colors, dialog_controls::Metrics};
use gpui_kit::{
    assets::IconName,
    component::{h_flex, v_flex, ActiveTheme, Icon},
    prelude::FluentBuilder,
};

pub(super) fn icon(name: IconName, size: Pixels) -> Icon {
    Icon::from(name).size(size).flex_shrink_0()
}

impl UpdateCheck {
    fn header(&self, m: &Metrics, c: Colors) -> Div {
        v_flex()
            .gap(m.dp(6.))
            .pr(m.dp(40.))
            .flex_shrink_0()
            .child(
                h_flex()
                    .gap(m.dp(8.))
                    .text_size(m.dp(18.))
                    .line_height(m.dp(28.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(icon(IconName::CircleArrowUp, m.dp(20.)).text_color(c.primary_text()))
                    .child(message("versionTitle")),
            )
            .child(
                div()
                    .text_color(c.muted_fg)
                    .child(message("updateDescription")),
            )
    }

    pub(super) fn ready_message(&self) -> &'static str {
        match (
            self.status,
            self.supports_handoff(),
            crate::native_language::english(),
        ) {
            (Phase::Launched, _, true) => {
                "Installer opened. Follow the instructions in the installer."
            }
            (Phase::Launched, _, false) => "安装向导已打开，请在向导中继续。",
            (_, false, true) => "The installer is verified and ready to open.",
            (_, false, false) => "安装向导已下载并校验，可以打开。",
            _ => message("updateDownloadedHint"),
        }
    }

    fn status(&self, c: Colors) -> (IconName, String, Hsla) {
        match self.status {
            Phase::Checking => (
                IconName::LoaderCircle,
                message("checking").into(),
                c.muted_fg,
            ),
            Phase::Preparing => (
                IconName::LoaderCircle,
                message("updateTasks.saving").into(),
                c.muted_fg,
            ),
            Phase::Waiting => (
                IconName::Clock,
                message("updateTasks.waiting").into(),
                c.muted_fg,
            ),
            Phase::Failed => (
                IconName::ShieldAlert,
                self.error
                    .clone()
                    .unwrap_or_else(|| message("updateErrors.unknown").into()),
                c.danger(),
            ),
            Phase::Ready | Phase::Launched => (
                IconName::CircleCheck,
                self.ready_message().into(),
                c.primary_text(),
            ),
            _ => match self.available() {
                Some(version) => (
                    IconName::CircleArrowUp,
                    message("foundUpdate").replace("{version}", version),
                    c.muted_fg,
                ),
                None => (
                    IconName::CircleCheck,
                    message("alreadyLatest").into(),
                    c.primary_text(),
                ),
            },
        }
    }

    fn status_line(&self, m: &Metrics, c: Colors) -> Div {
        let (symbol, label, color) = self.status(c);
        let glyph = if self.checking() {
            crate::running_badge::spinner(m.dp(16.), color, Duration::from_secs(1))
                .into_any_element()
        } else {
            icon(symbol, m.dp(16.)).into_any_element()
        };
        let row = h_flex()
            .id("update-state")
            .role(Role::Status)
            .aria_label(label.clone())
            .items_start()
            .gap(m.dp(8.))
            .text_color(color)
            .child(div().mt(m.dp(2.)).child(glyph))
            .child(div().min_w_0().flex_1().child(label));
        let mut section = v_flex().gap_1().child(row).flex_shrink_0();
        if self.status == Phase::Waiting {
            section = section.children(
                self.error
                    .clone()
                    .map(|value| div().text_color(c.muted_fg).child(value)),
            );
        }
        if self.release.as_ref().is_some_and(|r| r.required()) {
            let hint = self.deadline_hint();
            section = section.child(div().text_color(c.danger()).child(hint));
        }
        section
    }

    fn recovery_notice(&self, m: &Metrics, cx: &Context<Self>) -> Div {
        let mut section = v_flex().gap_2().text_color(Colors::get(cx).danger());
        let Some(error) = &self.recovery_error else {
            return section;
        };
        let details = m
            .button("recovery-details", message("updateTasks.details"), false)
            .aria_expanded(self.show_recovery)
            .on_click(cx.listener(|s, _, _, cx| {
                s.show_recovery = !s.show_recovery;
                cx.notify();
            }));
        let retry = m
            .button(
                "retry-recovery",
                message("updateTasks.retryRecovery"),
                false,
            )
            .disabled(self.checking() || self.recovering)
            .on_click(cx.listener(|s, _, w, cx| {
                s.focus_dialog(w, cx);
                s.recover(cx);
            }));
        section = section
            .child(message("updateTasks.recoveryFailed"))
            .child(h_flex().gap_2().flex_wrap().child(details).child(retry));
        section.when(self.show_recovery, |v| {
            v.child(div().text_xs().child(error.clone()))
        })
    }
}

impl Render for UpdateCheck {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.layout() {
            DialogLayout::UpdateProgress => return self.progress_body(w, cx).into_any_element(),
            DialogLayout::UpdateRequired => return self.required_view(w, cx).into_any_element(),
            _ => {}
        }
        let m = Metrics::new(self.scale.get(), cx);
        let c = Colors::get(cx);
        let narrow = w.viewport_size().width < px(640.);
        let height = (w.viewport_size().height * 0.85).min(w.rem_size() * 48.);
        let minimum = if self.supports_handoff() { 36. } else { 25. };
        let compact = height < w.rem_size() * minimum || self.show_recovery;
        let version = h_flex()
            .justify_between()
            .gap_4()
            .flex_shrink_0()
            .child(
                div()
                    .text_color(c.muted_fg)
                    .child(message("currentVersion")),
            )
            .child(
                div()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(format!("v{}", release::current_version())),
            );
        let section = v_flex()
            .min_h_0()
            .gap(m.dp(16.))
            .py(m.dp(16.))
            .border_y_1()
            .border_color(c.border)
            .child(version)
            .child(self.status_line(&m, c))
            .when(self.recovery_error.is_some(), |s| {
                s.child(self.recovery_notice(&m, cx))
            })
            .child(self.release_notes(&m, cx));
        v_flex()
            .id("software-update-body")
            .relative()
            .w_full()
            .min_h_0()
            .max_h(height)
            .when(compact, |v| v.overflow_y_scroll())
            .when(!compact, |v| v.overflow_hidden())
            .p(m.dp(if narrow { 20. } else { 24. }))
            .font(crate::dialog_controls::font())
            .text_size(m.dp(14.))
            .line_height(m.dp(20.))
            .text_color(c.foreground)
            .child(self.header(&m, c))
            .child(section)
            .child(self.footer(&m, narrow, cx))
            .when(self.closable(cx), |v| v.child(m.close()))
            .into_any_element()
    }
}
