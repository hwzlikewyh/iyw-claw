use super::*;
use serde_json::Value;

pub(super) fn auth_profile(api: &Service, action: &str, args: Value) -> Result<Profile, String> {
    let response = api.auth(action, args)?;
    match response.get("profile").filter(|p| p.is_object()) {
        Some(profile) => {
            serde_json::from_value(profile.clone()).map_err(|_| "无法读取空间回执".into())
        }
        None => api.profile(),
    }
}

impl Workspace {
    pub(super) fn sync_space_services(&mut self, cx: &mut Context<Self>) {
        let profile = &self.home.account.profile;
        if self.space_picker.syncing || !profile.logged_in || self.api.is_none() {
            return;
        }
        let user = profile.user_id.clone();
        let org = profile.org_code.clone();
        self.space_picker.syncing = true;
        self.space_picker.sync_notice = None;
        self.run(
            cx,
            move |api| auth_profile(&api, "recover_workspace", serde_json::json!({})),
            move |s, result, cx| {
                s.space_picker.syncing = false;
                let current = &s.home.account.profile;
                if !current.logged_in || current.user_id != user || current.org_code != org {
                    return;
                }
                match result {
                    Ok(profile)
                        if profile.logged_in && (user.is_none() || profile.user_id == user) =>
                    {
                        let pending =
                            profile.workspace_pending || profile.business_credentials_pending;
                        s.set_account(profile, cx);
                        if pending {
                            s.space_picker.sync_notice = Some("服务尚未就绪，可稍后重试。".into());
                        }
                    }
                    Ok(_) => {
                        s.space_picker.sync_notice = Some("账号已变化，请刷新账户资料。".into())
                    }
                    Err(error) => {
                        s.space_picker.sync_notice = Some(crate::request_error::sanitize(&error))
                    }
                }
            },
        );
        cx.notify();
    }
}
pub(super) fn notice(work: &Workspace, owner: &WeakEntity<Workspace>, cx: &App) -> Option<Div> {
    let profile = &work.home.account.profile;
    if !profile.workspace_pending && !profile.business_credentials_pending {
        return None;
    }
    let c = Colors::get(cx);
    let busy = work.space_picker.syncing;
    let message = if profile.workspace_pending {
        "正在核对当前空间"
    } else {
        "空间服务待同步"
    };
    let owner = owner.clone();
    Some(
        v_flex()
            .px_2()
            .py_1()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Icon::from(IconName::RefreshCw)
                            .size(rems(0.875))
                            .text_color(c.primary_text()),
                    )
                    .child(div().flex_1().text_xs().child(message))
                    .child(
                        Button::new("sync-space-services")
                            .accessibility_label("重新同步")
                            .disabled(busy)
                            .rounded(px(6.))
                            .px_2()
                            .py_1()
                            .text_xs()
                            .bg(c.primary.opacity(0.08))
                            .text_color(c.primary_text())
                            .child(if busy { "同步中…" } else { "重新同步" })
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |s, cx| s.sync_space_services(cx));
                            }),
                    ),
            )
            .children(
                work.space_picker
                    .sync_notice
                    .clone()
                    .map(|s| div().text_xs().text_color(c.muted_fg).child(s)),
            ),
    )
}
