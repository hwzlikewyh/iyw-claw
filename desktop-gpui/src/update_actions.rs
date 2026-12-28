use super::view::icon;
use super::*;
use crate::{appearance::Colors, dialog_controls::Metrics};
use gpui_kit::{
    assets::IconName,
    base::Button,
    component::{h_flex, v_flex},
    prelude::FluentBuilder,
};
impl UpdateCheck {
    // 操作按钮会在加载态被替换。先把焦点交回弹窗，使 Esc 和 Tab 仍能命中它。
    pub(super) fn focus_dialog(&self, w: &mut Window, cx: &mut App) {
        if let Some(dialog) = &self.modal {
            let _ = dialog.update(cx, |s, cx| s.focus(w, cx));
        }
    }

    fn busy_action(&self, m: &Metrics, cx: &Context<Self>) -> Button {
        let label = if self.status == Phase::Checking {
            message("checking")
        } else {
            message("updating")
        };
        let c = Colors::get(cx);
        m.button("update-busy", label, true)
            .disabled(true)
            .flex_row_reverse()
            .child(crate::running_badge::spinner(
                m.dp(16.),
                c.background,
                Duration::from_secs(1),
            ))
    }

    fn prepared_action(&self, m: &Metrics, cx: &Context<Self>) -> Button {
        let label = if self.supports_handoff() {
            message("installDownloadedUpdate")
        } else if crate::native_language::english() {
            "Open installer"
        } else {
            "打开安装向导"
        };
        m.button("install-update", label, true)
            .flex_row_reverse()
            .child(icon(IconName::CircleArrowUp, m.dp(16.)))
            .on_click(cx.listener(|s, _, w, cx| {
                s.focus_dialog(w, cx);
                s.install(Intent::Manual, cx);
            }))
    }

    pub(super) fn action(&self, m: &Metrics, cx: &Context<Self>) -> Button {
        if self.checking() || self.recovering {
            return self.busy_action(m, cx);
        }
        if self.is_prepared() {
            return self.prepared_action(m, cx);
        }
        if let Some(version) = self.available() {
            if !self.can_download() {
                return m
                    .button(
                        "view-update",
                        message("viewRelease").replace("{version}", version),
                        true,
                    )
                    .flex_row_reverse()
                    .child(icon(IconName::CircleArrowUp, m.dp(16.)))
                    .on_click(|_, _, cx| release::view_release(cx));
            }
            let label = if self.status == Phase::Failed {
                message("retryUpdate").into()
            } else {
                message("upgradeTo").replace("{version}", version)
            };
            return m
                .button("download-update", label, true)
                .flex_row_reverse()
                .child(icon(IconName::Download, m.dp(16.)))
                .on_click(cx.listener(|s, _, w, cx| {
                    s.focus_dialog(w, cx);
                    s.prepare(Some(Intent::Manual), cx);
                }));
        }
        m.button("check-update", message("checkUpdate"), true)
            .flex_row_reverse()
            .child(icon(IconName::RefreshCw, m.dp(16.)))
            .on_click(cx.listener(|s, _, w, cx| {
                s.focus_dialog(w, cx);
                s.query(CheckReason::Manual, cx);
            }))
    }

    fn task_actions(&self, m: &Metrics, narrow: bool, cx: &Context<Self>) -> Div {
        let waiting = self.status == Phase::Waiting;
        let action = if waiting {
            "updateTasks.cancel"
        } else {
            "updateTasks.afterTasks"
        };
        let after = m
            .button("after-tasks", message(action), false)
            .when(!waiting, |b| {
                b.flex_row_reverse().child(icon(IconName::Clock, m.dp(16.)))
            })
            .on_click(cx.listener(move |s, _, w, cx| {
                s.focus_dialog(w, cx);
                if waiting {
                    s.cancel_wait(cx)
                } else {
                    s.install(Intent::WhenIdle, cx)
                }
            }));
        let force = m
            .button("force-update", message("updateTasks.force"), false)
            .flex_row_reverse()
            .child(icon(IconName::RotateCcw, m.dp(16.)))
            .on_click(cx.listener(|s, _, w, cx| {
                s.focus_dialog(w, cx);
                s.install(Intent::Force, cx);
            }));
        v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .justify_end()
                    .flex_wrap()
                    .gap_2()
                    .child(after.min_w(m.dp(144.)).when(narrow, |b| b.w_full()))
                    .child(force.min_w(m.dp(144.)).when(narrow, |b| b.w_full())),
            )
            .child(
                div()
                    .text_color(Colors::get(cx).muted_fg)
                    .child(message("updateTasks.forceHint")),
            )
    }

    pub(super) fn footer(&self, m: &Metrics, narrow: bool, cx: &Context<Self>) -> Div {
        let c = Colors::get(cx);
        let mut footer = v_flex()
            .flex_shrink_0()
            .gap(m.dp(12.))
            .mt(m.dp(16.))
            .pt(m.dp(16.))
            .border_t_1()
            .border_color(c.border)
            .items_end();
        if self.supports_handoff() && !self.checking() && !self.recovering {
            footer = footer.child(self.task_actions(m, narrow, cx));
        }
        if self.status != Phase::Waiting {
            footer = footer.child(
                self.action(m, cx)
                    .justify_center()
                    .min_w(m.dp(144.))
                    .when(narrow, |b| b.w_full()),
            );
        }
        footer
    }
}
