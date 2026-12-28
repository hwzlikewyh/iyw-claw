use super::*;
use crate::dialog_controls::text;
use gpui_kit::component::{h_flex, v_flex};
use std::time::Duration;

const PROFILE_INTERVAL: Duration = Duration::from_secs(60);

impl Workspace {
    pub fn setup_account(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.entity();
        cx.subscribe_in(&owner, w, |s, _, _: &crate::announcement::AccountChanged, w, cx| {
            s.reset_announcements(w, cx);
            s.check_announcements(w, cx);
        }).detach();
        self.refresh_account(w, cx);
        cx.observe_window_visibility(w, |s, visibility, w, cx| {
            if visibility.is_visible() && s.home.account.refresh_due(PROFILE_INTERVAL) {
                s.refresh_account(w, cx);
            }
        })
        .detach();
        cx.spawn_in(w, async move |view, cx| loop {
            cx.background_executor()
                .timer(PROFILE_INTERVAL)
                .await;
            if view
                .update_in(cx, |s, w, cx| {
                    if w.is_visible() && s.home.account.profile.logged_in {
                        if s.home.account.refresh_due(PROFILE_INTERVAL / 2) {
                            s.refresh_account(w, cx);
                        }
                        s.check_announcements(w, cx);
                    }
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
    }
}
impl Login {
    pub(super) fn check_session(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error.clear();
        self.mode = Mode::Checking;
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.profile() })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(profile) if profile.logged_in => s.accept_profile(profile, w, cx),
                    Ok(profile) => {
                        let _ = s
                            .owner
                            .update(cx, |owner, cx| owner.set_account(profile, cx));
                        s.switch(Mode::Wechat, w, cx);
                    }
                    Err(error) => {
                        s.error = error;
                        s.mode = Mode::CheckFailed;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(super) fn check_status(&self, cx: &mut Context<Self>) -> Div {
        let checking = self.mode == Mode::Checking;
        let mut content = v_flex()
            .min_h(px(256.))
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(div().text_lg().child(text(if checking {
                "正在检查账户"
            } else {
                "无法检查登录状态"
            })))
            .child(
                div()
                    .text_sm()
                    .text_color(self.colors.muted_fg)
                    .child(text(if checking {
                        "正在确认登录状态。"
                    } else {
                        "请检查网络连接后重试。"
                    })),
            );
        if !checking {
            content = content
                .child(
                    div()
                        .text_xs()
                        .text_color(self.colors.danger())
                        .child(text(self.error.clone())),
                )
                .child(
                    crate::dialog_controls::Metrics::new(1., cx)
                        .button("retry-profile", "重试", true)
                        .on_click(cx.listener(|s, _, w, cx| s.check_session(w, cx))),
                );
        }
        content
    }
}

pub(crate) fn window_controls() -> Div {
    let mut controls = h_flex().absolute().top_0().right_0();
    for (i, (label, icon)) in [
        ("最小化", gpui_kit::assets::IconName::Minus),
        ("最大化", gpui_kit::assets::IconName::Square),
        ("关闭窗口", gpui_kit::assets::IconName::X),
    ]
    .into_iter()
    .enumerate()
    {
        controls = controls.child(
            gpui_kit::base::Button::new(("login-window", i))
                .accessibility_label(label)
                .tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(label).build(w, cx))
                .flex()
                .items_center()
                .justify_center()
                .w(px(46.))
                .h(px(32.))
                .text_color(white())
                .hover(|s| s.bg(white().opacity(0.15)))
                .child(gpui_kit::component::Icon::from(icon).size(px(14.)))
                .on_click(move |_, w, _| match i {
                    0 => w.minimize_window(),
                    1 => w.zoom_window(),
                    _ => w.remove_window(),
                }),
        );
    }
    controls
}
