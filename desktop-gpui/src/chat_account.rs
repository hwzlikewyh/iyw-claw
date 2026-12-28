use super::AccountState;
use crate::{account_data::Profile, service::Service, workspace::Workspace};
use gpui_kit::{App, Context, Entity, EventEmitter, WeakEntity};

pub(crate) const ACCOUNT_CHANGED: &str = "账号或空间已变化，草稿已保留，请确认后重新发送。";
const PROFILE_MAX_AGE: std::time::Duration = std::time::Duration::from_secs(90);

#[derive(Clone, Copy)]
pub(crate) enum ChatAccount {
    Current,
    Verify,
    Pending,
}

pub(super) struct AccountRefreshed;
impl EventEmitter<AccountRefreshed> for Workspace {}

impl AccountState {
    pub(super) fn changed(&self, next: &Profile) -> bool {
        self.profile.user_id != next.user_id
            || self.profile.org_code != next.org_code
            || self.profile.logged_in != next.logged_in
    }

    fn copy_verification(&mut self, source: &Self) {
        self.profile = source.profile.clone();
        self.checked = source.checked;
        self.verified_at = source.verified_at;
        self.error = source.error.clone();
    }

    pub(crate) fn for_pane(&self, owner: WeakEntity<Workspace>) -> Self {
        let mut account = Self::default();
        account.copy_verification(self);
        account.primary = self.primary.clone().or(Some(owner));
        account
    }

    pub(crate) fn refresh_due(&self, age: std::time::Duration) -> bool {
        self.profile.logged_in && self.verified_at.is_none_or(|at| at.elapsed() >= age)
    }

    pub(crate) fn pending_check(&self, cx: &App) -> Option<tokio::sync::watch::Receiver<()>> {
        if !matches!(self.chat_account(), ChatAccount::Verify) {
            return None;
        }
        let owner = self.primary.as_ref().and_then(WeakEntity::upgrade);
        let source = owner.as_ref().map_or(self, |w| &w.read(cx).home.account);
        source.refreshing.as_ref().map(|check| check.subscribe())
    }

    fn after_check(&self) -> Result<ChatAccount, String> {
        if self.error.is_some() {
            return Err("账户检查失败，草稿已保留，请稍后重试。".into());
        }
        if !self.profile.logged_in {
            return Err("请点击左下角账户登录，再发送消息".into());
        }
        Ok(self.chat_account())
    }

    // 复用左下角刚确认的身份。消费准入与空间切换仍由原发送接口逐次检查。
    pub(crate) fn chat_account(&self) -> ChatAccount {
        if self.profile.workspace_pending {
            return ChatAccount::Pending;
        }
        if !self.profile.logged_in
            || !self.checked
            || self.error.is_some()
            || self.profile.business_credentials_pending
            || self
                .profile
                .user_id
                .as_deref()
                .is_none_or(|id| id.trim().is_empty())
            || self.refresh_due(PROFILE_MAX_AGE)
        {
            return ChatAccount::Verify;
        }
        ChatAccount::Current
    }
}

impl ChatAccount {
    pub(crate) fn verify(self, api: &Service) -> Result<(), String> {
        match self {
            Self::Current => Ok(()),
            Self::Verify => api.require_account(),
            Self::Pending => Err("请先完成账户工作空间选择".into()),
        }
    }
}

impl Workspace {
    pub(crate) fn prompt_account(
        &self,
        prior: Option<u64>,
        waiting: bool,
    ) -> Result<ChatAccount, String> {
        if prior.is_some_and(|epoch| epoch != self.controls.epoch) {
            return Err(ACCOUNT_CHANGED.into());
        }
        if waiting {
            return self.home.account.after_check();
        }
        Ok(self.home.account.chat_account())
    }

    // 分屏和独立会话共用主窗的核对结果，不为每个窗口再启动账户轮询。
    pub(crate) fn follow_account(&mut self, account: AccountState, cx: &mut Context<Self>) {
        let owner = account.primary.as_ref().and_then(WeakEntity::upgrade);
        self.home.account = account;
        self.refresh_routes(cx);
        self.load_home(cx);
        let Some(owner) = owner else { return };
        cx.subscribe(
            &owner,
            |s, source: Entity<Workspace>, _: &AccountRefreshed, cx| {
                let account = &source.read(cx).home.account;
                let changed = s.home.account.changed(&account.profile)
                    || s.home.account.profile.workspace_pending != account.profile.workspace_pending;
                s.home.account.copy_verification(account);
                if changed {
                    s.invalidate_chat_account(cx);
                    s.restore_staged(cx);
                    s.refresh_routes(cx);
                    s.load_models(false, cx);
                }
                if changed || s.home.scenarios.is_none() {
                    s.load_home(cx);
                }
                cx.notify();
            },
        )
        .detach();
    }

    pub(super) fn invalidate_chat_account(&mut self, cx: &mut Context<Self>) {
        self.reset_home();
        self.preparation = None;
        if let Some(api) = &self.api {
            api.forget_model(None);
        }
        self.forget_recent_history();
        self.history.sync_receipts(None);
        self.session_usage = Default::default();
        self.controls.reset_account();
        self.delivery.reset_account();
        self.tree.changes = Default::default();
        self.tree.changes.needs_refresh = true;
        cx.emit(crate::announcement::AccountChanged);
        if self.selected.is_some() && !self.history.fetching {
            self.load_history(false, cx);
        }
        self.reset_bots();
        if self
            .page_view
            .as_ref()
            .is_some_and(|(title, _)| matches!(title.as_str(), "能力市场" | "市场详情与管理"))
        {
            self.page_request.take();
            self.page_view.take();
        }
    }
}
