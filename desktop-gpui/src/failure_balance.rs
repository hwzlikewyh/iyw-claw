use crate::workspace::Workspace;
use gpui_kit::*;
impl Workspace {
    pub(crate) fn refresh_failure_balance(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.failure.refresh_balance) {
            return;
        }
        let profile = &self.home.account.profile;
        let (user, org) = (profile.user_id.clone(), profile.org_code.clone());
        self.run(
            cx,
            |api| api.profile(),
            move |s, result, cx| {
                let current = &mut s.home.account.profile;
                if current.user_id != user || current.org_code != org {
                    return;
                }
                match result {
                    Ok(profile) if profile.user_id == user && profile.org_code == org => {
                        current.balance_points = profile.balance_points;
                        current.balance_expiry_time = profile.balance_expiry_time;
                        current.points_stale = profile.points_stale;
                    }
                    Ok(_) => {}
                    Err(error) => {
                        current.points_stale = true;
                        eprintln!(
                            "业务拒绝后刷新点数失败：{}",
                            crate::request_error::sanitize(&error)
                        );
                    }
                }
                cx.notify();
            },
        );
    }
}
