use super::*;
use crate::dialog_controls::{text, Metrics};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;

impl Login {
    pub(super) fn profile_panel(&self, cx: &mut Context<Self>) -> Div {
        let m = Metrics::new(self.scale.get(), cx);
        let p = &self.profile;
        let mut avatar = h_flex()
            .justify_center()
            .size(m.dp(44.))
            .rounded_full()
            .bg(self.colors.muted);
        let picture = self
            .owner
            .upgrade()
            .and_then(|v| v.read(cx).home.account.avatar.clone());
        avatar = match picture {
            Some(image) => avatar.child(img(image).size_full().rounded_full()),
            None => avatar.child(text(p.display().chars().next().unwrap_or('I').to_string())),
        };
        let identity = v_flex()
            .flex_1()
            .min_w_0()
            .gap(m.dp(2.))
            .child(
                div()
                    .truncate()
                    .text_size(m.dp(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(text(p.display().to_owned())),
            )
            .child(
                div()
                    .truncate()
                    .text_size(m.dp(14.))
                    .text_color(self.colors.muted_fg)
                    .child(text(
                        p.org_name
                            .as_deref()
                            .or(p.phone.as_deref())
                            .unwrap_or("账号已连接")
                            .to_owned(),
                    )),
            );
        let mut balance = v_flex()
            .gap(m.dp(12.))
            .p(m.dp(16.))
            .border_1()
            .border_color(self.colors.primary.opacity(0.10))
            .rounded(m.dp(18.))
            .bg(self
                .colors
                .background
                .blend(self.colors.primary.opacity(0.035)))
            .child(self.info_row("点数", p.points(), true));
        if let Some(expiry) = &p.balance_expiry_time {
            balance = balance.child(self.info_row("到期时间", expiry.clone(), false));
        }
        let mut details = v_flex()
            .gap(m.dp(12.))
            .p(m.dp(16.))
            .border_1()
            .rounded(m.dp(14.))
            .border_color(self.colors.border)
            .bg(self
                .colors
                .background
                .blend(self.colors.muted.opacity(0.15)));
        for (name, value) in [
            ("用户 ID", &p.user_id),
            ("手机", &p.phone),
            ("组织", &p.org_name),
        ] {
            details = details.child(
                self.info_row(
                    name,
                    value
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("-")
                        .into(),
                    false,
                ),
            );
        }
        let actions = h_flex()
            .justify_end()
            .gap(m.dp(8.))
            .child(
                m.button("refresh-account", "刷新点数", false)
                    .h(m.dp(32.))
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| s.profile_action(false, w, cx))),
            )
            .child(
                m.button("ask-logout", "退出登录", false)
                    .h(m.dp(32.))
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| s.show_logout(w, cx))),
            );
        v_flex()
            .min_h(m.dp(272.))
            .gap(m.dp(20.))
            .child(h_flex().gap(m.dp(12.)).child(avatar).child(identity))
            .child(balance)
            .when(p.points_stale, |s| s.child(text("点数暂时未更新")))
            .child(details)
            .child(actions)
    }
    fn info_row(&self, label: &'static str, value: String, mono: bool) -> Div {
        h_flex()
            .justify_between()
            .gap(px(12.))
            .text_sm()
            .child(div().text_color(self.colors.muted_fg).child(text(label)))
            .child(
                div()
                    .truncate()
                    .when(mono, |s| s.font_family("Consolas"))
                    .child(text(value)),
            )
    }
    fn show_logout(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.mode = Mode::Logout;
        if let Some(modal) = self.modal.as_ref() {
            let _ = modal.update(cx, |m, cx| m.set_layout(DialogLayout::Logout, cx));
        }
        w.refresh();
        cx.notify();
    }
    pub(super) fn profile_action(&mut self, logout: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let api = self.api.clone();
        self.error.clear();
        self.busy = true;
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if logout {
                        api.call::<Value>("iyw_account_logout", json!({}))?;
                        Ok(Profile::default())
                    } else {
                        api.profile()
                    }
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.busy = false;
                match result {
                    Ok(profile) if !profile.logged_in => {
                        s.accept_profile(profile, w, cx);
                        let owner = s.owner.clone();
                        w.defer(cx, move |w, cx| {
                            let _ = owner.update(cx, |o, cx| o.account_window(true, w, cx));
                        });
                    }
                    Ok(profile) => {
                        s.profile = profile.clone();
                        let _ = s.owner.update(cx, |o, cx| {
                            o.set_account(profile, cx);
                            cx.notify();
                        });
                    }
                    Err(error) => s.error = error,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn logout_panel(&self, cx: &mut Context<Self>) -> Div {
        let m = Metrics::new(self.scale.get(), cx);
        let prompt = v_flex()
            .gap(m.dp(6.))
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::MEDIUM)
                    .child(text("退出当前账户？")),
            )
            .child(div().text_sm().text_color(self.colors.muted_fg).child(text(
                "退出后需重新登录才能使用账户服务。本地项目和会话将保留。",
            )));
        let footer = h_flex()
            .justify_end()
            .gap(m.dp(8.))
            .child(
                m.button("cancel-signout", "取消", false)
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| s.close(w, cx))),
            )
            .child(
                m.button("confirm-signout", "退出登录", true)
                    .bg(self.colors.danger()).text_color(white())
                    .hover({let danger=self.colors.danger();move|v|v.bg(danger.opacity(0.85))})
                    .disabled(self.busy)
                    .on_click(cx.listener(|s, _, w, cx| s.profile_action(true, w, cx))),
            );
        v_flex()
            .p(m.dp(24.))
            .gap(m.dp(24.))
            .child(prompt)
            .when(!self.error.is_empty(), |v| v.child(self.inline_error()))
            .child(footer)
    }
}
