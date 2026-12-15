use super::candidates::Selection;
use super::{
    protocol::{access, expired, Access, Change, Snapshot},
    AccountMemoryAction, AccountMemoryStatus, UserMemoryService,
};
use crate::app_error::{AppCommandError, AppErrorCode};
use std::sync::Arc;

impl UserMemoryService {
    pub(super) async fn sync_account(
        &self,
        action: Option<AccountMemoryAction>,
    ) -> Result<AccountMemoryStatus, AppCommandError> {
        let auth = access().ok_or_else(expired)?;
        let _lock = self.account.busy.lock().await;
        if !auth.current() {
            return Err(expired());
        }
        let result = self.exchange(&auth, action).await;
        if !auth.current() {
            self.account.reset();
            return Err(expired());
        }
        if let Err(err) = &result {
            if err.code == AppErrorCode::Conflict {
                return result;
            }
            if err.code == AppErrorCode::AuthenticationFailed
                || err.code == AppErrorCode::ConfigurationInvalid
            {
                self.account.reset();
            }
            let mut state = self.account.lock();
            state.status.state = if err.code == AppErrorCode::PermissionDenied {
                "disabled"
            } else {
                "offline"
            }
            .into();
            state.status.detail = Some(err.message.clone());
            tracing::debug!(code=?err.code,"[account-memory] synchronization deferred");
        }
        result
    }

    async fn exchange(
        &self,
        auth: &Access,
        action: Option<AccountMemoryAction>,
    ) -> Result<AccountMemoryStatus, AppCommandError> {
        if let Some(status) = self.check_enabled().await? {
            return Ok(status);
        }
        let mut remote = self.pull(auth).await?;
        let other = self.select_store(auth, &remote.scope).await?;
        let target = other.as_deref().unwrap_or(self);
        let mut state = target.selection(&remote.scope).await?;
        if let Some(command) = action {
            if let Err(err) = state.apply_user_action(command, &remote) {
                self.account.changed.notify_one();
                return Err(err);
            }
        }
        state.plan(&remote);
        let change = state.changes(&remote);
        if !change.remove.is_empty() || !change.upserts.is_empty() {
            self.account.lock().status.pending = change.upserts.len() + change.remove.len();
            target.check_source(&state.fingerprint, auth).await?;
            let next = auth.request("sync", &change, &remote.scope).await?;
            if next.unchanged || next.version == remote.version {
                return Err(AppCommandError::network("记忆同步版本无效"));
            }
            remote = next;
        }
        state.accepted(&remote);
        let (_guard, _file) = target.acquire_locks().await?;
        target.commit_ledger(auth, &state).await?;
        self.finish_exchange(auth, other.as_deref(), (remote, state))
    }

    async fn check_enabled(&self) -> Result<Option<AccountMemoryStatus>, AppCommandError> {
        if let Ok(target) = self.account_target() {
            let selected = target.as_deref().unwrap_or(self);
            let policy = selected.load_policy_unrecovered().await?;
            if !policy.enabled {
                let mut state = self.account.lock();
                state.remote = Default::default();
                state.visible = None;
                state.status = AccountMemoryStatus {
                    state: "disabled".into(),
                    ..Default::default()
                };
                if let Some(other) = &target {
                    let mut active = other.account.lock();
                    active.remote = Default::default();
                    active.visible = None;
                }
                return Ok(Some(state.status.clone()));
            }
        }
        Ok(None)
    }

    async fn pull(&self, auth: &Access) -> Result<Snapshot, AppCommandError> {
        let cached = self.account.data();
        let scope = cached
            .as_ref()
            .map(|s| s.scope.as_str())
            .unwrap_or_default();
        let version = cached
            .as_ref()
            .map(|s| s.version.as_str())
            .unwrap_or_default();
        let mut remote = auth
            .request(
                "sync",
                &Change {
                    scope,
                    version,
                    ..Default::default()
                },
                scope,
            )
            .await?;
        if remote.unchanged {
            let spaces = std::mem::take(&mut remote.vector_spaces);
            remote = cached
                .as_deref()
                .filter(|s| s.version == remote.version)
                .cloned()
                .ok_or_else(expired)?;
            remote.vector_spaces = spaces;
        }
        Ok(remote)
    }

    async fn commit_ledger(&self, auth: &Access, state: &Selection) -> Result<(), AppCommandError> {
        if !auth.current() {
            return Err(expired());
        }
        let prior = self.read_ledger()?;
        // 清空可能发生在网络往返期间，不能用旧的选择结果抹去待撤回项。
        if !prior.pending.is_subset(&state.original_pending) {
            self.account.changed.notify_one();
            return Err(super::super::helpers::conflict("本机已清空，正在重新同步"));
        }
        if prior != state.ledger {
            self.store_ledger(&state.ledger)?;
        }
        if self.current_catalog_revision().await? != state.fingerprint {
            self.account.changed.notify_one();
            return Err(super::super::helpers::conflict(
                "本机记忆发生变化，将重新同步",
            ));
        }
        Ok(())
    }

    fn finish_exchange(
        &self,
        auth: &Access,
        other: Option<&Self>,
        result: (Snapshot, Selection),
    ) -> Result<AccountMemoryStatus, AppCommandError> {
        let (remote, state) = result;
        let status = AccountMemoryStatus {
            state: "ready".into(),
            locked: false,
            count: remote.items.len(),
            pending: 0,
            excluded: state.excluded + state.ledger.suppressed.len(),
            version: remote.version.clone(),
            last_sync: Some(chrono::Utc::now().to_rfc3339()),
            detail: None,
        };
        let remote = Arc::new(remote);
        let mut visible = (*remote).clone();
        visible
            .items
            .retain(|item| !state.ledger.uploaded.contains_key(&item.key));
        let additional = (!visible.items.is_empty()).then(|| Arc::new(visible));
        if let Some(other) = other {
            other.publish(auth, remote.clone(), &status, additional)?;
            self.publish(auth, remote, &status, None)?;
        } else {
            self.publish(auth, remote, &status, additional)?;
        }
        Ok(status)
    }

    fn publish(
        &self,
        auth: &Access,
        data: Arc<Snapshot>,
        status: &AccountMemoryStatus,
        visible: Option<Arc<Snapshot>>,
    ) -> Result<(), AppCommandError> {
        if !auth.current() {
            return Err(expired());
        }
        let mut current = self.account.lock();
        if current.fingerprint != Some(auth.fingerprint) || auth.cancel.is_cancelled() {
            return Err(expired());
        }
        if current.scope != data.scope {
            return Err(expired());
        }
        if current.remote.vector_spaces != data.vector_spaces {
            current.query_vector = None;
            current.vectors.clear();
        }
        if current.remote.version != data.version {
            let keys = data
                .items
                .iter()
                .map(|i| i.key.as_str())
                .collect::<std::collections::BTreeSet<_>>();
            current.vectors.retain(|(id, _)| keys.contains(id.as_str()));
        }
        current.visible = visible;
        current.remote = data;
        current.status = status.clone();
        Ok(())
    }

    async fn check_source(&self, revision: &str, auth: &Access) -> Result<(), AppCommandError> {
        let (_guard, _file) = self.acquire_locks().await?;
        if !auth.current() || self.current_catalog_revision().await? != revision {
            self.account.changed.notify_one();
            return Err(super::super::helpers::conflict(
                "本机记忆发生变化，将重新同步",
            ));
        }
        Ok(())
    }
}

impl super::candidates::Selection {
    fn apply_user_action(
        &mut self,
        command: AccountMemoryAction,
        remote: &Snapshot,
    ) -> Result<(), AppCommandError> {
        let conflict = || super::super::helpers::conflict("账号记忆已更新，请刷新后再操作");
        match command {
            AccountMemoryAction::Withdraw { key, version }
                if version == remote.version && remote.items.iter().any(|i| i.key == key) =>
            {
                self.ledger.pending.insert(key.clone());
                self.ledger.suppressed.insert(key);
            }
            AccountMemoryAction::Restore { key, version }
                if version == remote.version && self.eligible.contains_key(&key) =>
            {
                self.ledger.suppressed.remove(&key);
                self.ledger.restored.insert(key);
            }
            _ => return Err(conflict()),
        }
        Ok(())
    }
}
