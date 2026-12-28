use crate::{
    account_data::Profile,
    dialog_controls::{font, text},
    sidebar_controls as controls,
    workspace::Workspace,
};
use gpui_kit::{
    base::Button,
    component::{h_flex, v_flex},
    prelude::FluentBuilder,
    *,
};
use std::sync::Arc;

#[path = "chat_account.rs"]
mod chat;
pub(crate) use chat::{ChatAccount, ACCOUNT_CHANGED};

#[derive(Default)]
pub struct AccountState {
    pub profile: Profile,
    pub(crate) announcements: crate::announcement::Announcements,
    pub avatar: Option<Arc<Image>>,
    avatar_url: Option<String>,
    revision: u64,
    verified_at: Option<std::time::Instant>,
    primary: Option<WeakEntity<Workspace>>,
    pub error: Option<String>,
    pub menu: bool,
    pub(super) position: popover::MenuPosition,
    pub checked: bool,
    refreshing: Option<tokio::sync::watch::Sender<()>>,
}

impl Workspace {
    pub fn refresh_account(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.home.account.refreshing.is_some() {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.home.account.refreshing = Some(tokio::sync::watch::channel(()).0);
        let revision = self.home.account.revision;
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.profile() })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                if s.home.account.revision != revision {
                    return;
                }
                s.home.account.refreshing = None;
                s.home.account.checked = true;
                match result {
                    Ok(profile) => {
                        let needs_login = !profile.logged_in;
                        s.set_account(profile, cx);
                        if needs_login {
                            s.home.account.menu = false;
                            s.account_window(true, w, cx);
                        }
                    }
                    Err(error) => {
                        s.home.account.error = Some(error);
                        cx.emit(chat::AccountRefreshed);
                        if s.home.scenarios.is_none() {
                            s.load_home(cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub fn set_account(&mut self, profile: Profile, cx: &mut Context<Self>) {
        crate::plugin_presentation::refresh(&profile, self.api.clone(), cx);
        let refresh_home = self.home.account.changed(&profile)
            || self.home.account.profile.workspace_pending != profile.workspace_pending;
        if refresh_home {
            self.invalidate_chat_account(cx);
        }
        let account = &mut self.home.account;
        account.revision += 1;
        account.refreshing = None;
        account.error = None;
        account.checked = true;
        account.verified_at = profile.logged_in.then(std::time::Instant::now);
        let url = profile.avatar().map(str::to_owned);
        account.profile = profile;
        let reuse_avatar = url == account.avatar_url && account.avatar.is_some();
        if refresh_home {
            self.restore_staged(cx);
            self.refresh_routes(cx);
        }
        cx.emit(chat::AccountRefreshed);
        if refresh_home || self.home.scenarios.is_none() {
            self.load_home(cx);
        }
        if reuse_avatar {
            self.load_models(false, cx);
            return;
        }
        self.home.account.avatar = None;
        self.home.account.avatar_url = url.clone();
        self.load_models(false, cx);
        if let Some(url) = url {
            let expected = url.clone();
            self.run(
                cx,
                move |api| api.account_image(&url),
                move |s, result, _| {
                    if s.home.account.avatar_url.as_deref() == Some(&expected) {
                        s.home.account.avatar = result.ok();
                    }
                },
            );
        }
    }

    pub(super) fn account_bar(&self, rail: bool, cx: &mut Context<Self>) -> Div {
        let colors = crate::appearance::Colors::get(cx);
        let state = &self.home.account;
        let profile = &state.profile;
        let label = if state.checked && (profile.logged_in || state.refreshing.is_none()) {
            profile.display()
        } else {
            "加载中..."
        };
        let balance = if profile.logged_in {
            profile.points()
        } else {
            "登录 iyw 账号".into()
        };
        let avatar = h_flex()
            .size(px(28.))
            .flex_shrink_0()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(colors.border)
            .bg(colors.muted);
        let avatar =
            match &state.avatar {
                Some(picture) => avatar.child(img(picture.clone()).size_full().rounded_full()),
                None => avatar.text_color(colors.muted_fg).text_size(px(14.)).child(
                    if profile.logged_in {
                        label
                            .chars()
                            .next()
                            .unwrap_or('I')
                            .to_uppercase()
                            .to_string()
                    } else {
                        "I".into()
                    },
                ),
            };
        let account = Button::new("account")
            .accessibility_label("iyw 账号")
            .tooltip(|w, cx| gpui_kit::component::tooltip::Tooltip::new("账号与设置").build(w, cx))
            .focus_visible(move |s| s.bg(colors.muted))
            .flex()
            .items_center()
            .min_w_0()
            .p(px(4.))
            .gap(px(6.))
            .rounded(px(8.))
            .child(avatar)
            .when(!rail, |s| {
                s.flex_1().child(
                    v_flex()
                        .min_w_0()
                        .flex_1()
                        .line_height(px(16.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(text(label.to_owned())),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(colors.muted_fg)
                                .child(text(balance)),
                        ),
                )
            })
            .hover(move |s| s.bg(colors.muted))
            .on_click(cx.listener(|s, _, w, cx| s.toggle_account_menu(w, cx)));
        let settings = colors
            .button(
                "settings",
                "设置",
                controls::icon(include_bytes!("../assets/sidebar/Settings.svg"), 14.),
            )
            .on_click(cx.listener(|s, _, w, cx| {
                s.close_sidebar_drawer(w, cx);
                s.settings(w, cx);
            }));
        let contents = if rail {
            v_flex().items_center().gap(px(4.)).py(px(2.))
        } else {
            h_flex().gap(px(4.)).py(px(2.))
        };
        let bounds = self.home.account.position.anchor.clone();
        let contents = contents.on_children_prepainted(move |children, _, _| {
            if let Some(first) = children.first() {
                bounds.set(Some(*first));
            }
        });
        let wrapper = v_flex()
            .border_t_1()
            .border_color(colors.border.opacity(0.7));
        if rail {
            wrapper
                .py(px(8.))
                .child(contents.child(account).child(settings))
        } else {
            wrapper
                .px(px(8.))
                .py(px(2.))
                .child(contents.child(account).child(settings))
        }
    }
}

#[path = "account_menu.rs"]
mod menu;

#[path = "account_popover.rs"]
mod popover;
