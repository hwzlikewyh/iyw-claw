use super::*;
use serde_json::json;

struct SwitchConfirmation {
    owner: WeakEntity<Workspace>,
    user: Option<String>,
    from: Option<String>,
    from_name: String,
    from_company: bool,
    target: AccountSpace,
    verify: bool,
    busy: bool,
    error: Option<String>,
    dialog: Option<WeakEntity<NativeDialog>>,
}

impl Workspace {
    pub(super) fn confirm_space(
        &mut self,
        target: AccountSpace,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let profile = &self.home.account.profile;
        if !profile.logged_in
            || !target.enabled
            || profile.org_code.as_deref() == Some(&target.org_code)
        {
            return;
        }
        let owner = cx.weak_entity();
        let panel = cx.new(|_| SwitchConfirmation {
            owner,
            user: profile.user_id.clone(),
            from: profile.org_code.clone(),
            from_name: profile
                .org_name
                .clone()
                .unwrap_or_else(|| "个人空间".into()),
            from_company: profile
                .org_list
                .iter()
                .any(|s| Some(&s.org_code) == profile.org_code.as_ref() && s.org_flag == 2),
            target,
            verify: false,
            busy: false,
            error: None,
            dialog: None,
        });
        let content = panel.clone();
        let guard = panel.downgrade();
        let modal = self.open_native_dialog(
            (
                DialogLayout::SpaceSwitch,
                "切换空间",
                Rc::new(move |_, _| content.clone().into_any_element()),
                Rc::new(move |cx| guard.upgrade().is_none_or(|p| !p.read(cx).busy)),
            ),
            w,
            cx,
        );
        panel.update(cx, |p, _| p.dialog = Some(modal.downgrade()));
    }
}

struct Reply {
    profile: Option<Profile>,
    error: Option<String>,
}

fn request(api: &Service, target: &str, verify: bool) -> Reply {
    let result = if verify {
        sync::auth_profile(api, "recover_workspace", json!({}))
    } else {
        sync::auth_profile(api, "switch_workspace", json!({"orgCode":target}))
    };
    match result {
        Ok(profile) => Reply {
            profile: Some(profile),
            error: None,
        },
        Err(error) => Reply {
            profile: api.profile().ok(),
            error: Some(crate::request_error::sanitize(&error)),
        },
    }
}

impl SwitchConfirmation {
    fn submit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        let work = owner.read(cx);
        let profile = &work.home.account.profile;
        if !profile.logged_in || profile.user_id != self.user {
            self.error = Some("账号已变化，请重新选择空间。".into());
            cx.notify();
            return;
        }
        if profile.org_code.as_ref() == Some(&self.target.org_code) && !profile.workspace_pending {
            self.dismiss(w, cx);
            return;
        }
        if !self.verify
            && (profile.org_code != self.from
                || !profile
                    .org_list
                    .iter()
                    .any(|s| s.org_code == self.target.org_code && s.enabled))
        {
            self.error = Some("空间列表已变化，请重新选择。".into());
            cx.notify();
            return;
        }
        let Some(api) = work.api.clone() else { return };
        let target = self.target.org_code.clone();
        let verify = self.verify;
        self.busy = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(w, async move |view, cx| {
            let reply = cx
                .background_executor()
                .spawn(async move { request(&api, &target, verify) })
                .await;
            let _ = view.update_in(cx, |panel, w, cx| panel.finish(reply, w, cx));
        })
        .detach();
    }

    fn finish(&mut self, reply: Reply, w: &mut Window, cx: &mut Context<Self>) {
        self.busy = false;
        let Some(profile) = reply.profile else {
            self.verify = true;
            self.error = Some("暂时无法确认切换结果，请重新核对。".into());
            cx.notify();
            return;
        };
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if owner.read(cx).home.account.profile.user_id != self.user
            || !profile.logged_in
            || profile
                .user_id
                .as_ref()
                .is_some_and(|id| Some(id) != self.user.as_ref())
        {
            self.error = Some("账号已变化，请关闭后重新选择。".into());
            cx.notify();
            return;
        }
        let changed =
            !profile.workspace_pending && profile.org_code.as_ref() == Some(&self.target.org_code);
        let pending = profile.workspace_pending;
        let needs_sync = profile.business_credentials_pending;
        // 未确认的简略回执可能只有目标代码，没有用户资料和空间列表。
        if profile.user_id.is_some() {
            owner.update(cx, |s, cx| s.set_account(profile, cx));
        }
        if changed {
            self.dismiss(w, cx);
            if needs_sync {
                owner.update(cx, |s, cx| s.sync_space_services(cx));
            }
        } else {
            self.verify = pending;
            self.error = Some(reply.error.unwrap_or_else(|| {
                if pending {
                    "暂未确认目标空间，请重新核对。".into()
                } else {
                    "当前仍在原空间，可重新切换。".into()
                }
            }));
        }
        cx.notify();
    }
    fn dismiss(&self, w: &mut Window, cx: &mut App) {
        if let Some(dialog) = &self.dialog {
            NativeDialog::dismiss(dialog, w, cx);
        }
    }
}

#[path = "space_switch_confirmation_view.rs"]
mod view;
