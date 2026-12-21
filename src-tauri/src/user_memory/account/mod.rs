//! 账号服务只缓存当前会话的云端投影。远端正文不写入文档、FTS、向量库或备份。
mod candidates;
mod cleanup;
mod graph;
mod ownership;
mod protocol;
mod store;
mod sync;
#[cfg(test)]
mod tests;
mod vector;
mod view;
use super::UserMemoryService;
use crate::app_error::AppCommandError;
use protocol::{access, expired, Access, Snapshot};
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, OnceLock,
};
use tokio::sync::{watch, Notify};

const OWNER_FILE: &str = ".memory-account-owner-v1.json";
const OWNER_LIMIT: usize = 128;
const POLL: std::time::Duration = std::time::Duration::from_secs(120);
const DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(700);
static LOGIN: OnceLock<watch::Sender<u64>> = OnceLock::new();
fn events() -> &'static watch::Sender<u64> {
    LOGIN.get_or_init(|| watch::channel(0).0)
}
pub(crate) fn login_epoch() -> u64 {
    *events().borrow()
}
pub(crate) fn account_available() {
    events().send_modify(|_| {});
}
pub(crate) fn account_changed() {
    events().send_modify(|v| *v = v.wrapping_add(1));
}

#[derive(Default)]
pub(in crate::user_memory) struct Runtime {
    pub(in crate::user_memory) changed: Arc<Notify>,
    busy: tokio::sync::Mutex<()>,
    state: Mutex<Session>,
    bound: AtomicBool,
    partition: Option<String>,
    started: AtomicBool,
}
#[derive(Default)]
struct Session {
    fingerprint: Option<[u8; 32]>,
    scope: String,
    remote: Arc<Snapshot>,
    visible: Option<Arc<Snapshot>>,
    other: Option<Arc<UserMemoryService>>,
    status: AccountMemoryStatus,
    query_vector: Option<(String, String, Vec<f32>)>,
    vectors: std::collections::BTreeSet<(String, String)>,
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AccountMemoryStatus {
    pub state: String,
    pub locked: bool,
    pub count: usize,
    pub pending: usize,
    pub excluded: usize,
    pub version: String,
    pub last_sync: Option<String>,
    pub detail: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum AccountMemoryAction {
    Status,
    Recent,
    Sync,
    Withdraw {
        key: String,
        version: String,
    },
    Restore {
        key: String,
        version: String,
    },
    Graph {
        document: super::UserMemoryDocumentId,
        id: String,
    },
}

impl Runtime {
    fn lock(&self) -> std::sync::MutexGuard<'_, Session> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn reset(&self) {
        let previous = std::mem::take(&mut *self.lock());
        if let Some(other) = previous.other {
            *other.account.lock() = Session::default();
        }
    }
    fn data(&self) -> Option<Arc<Snapshot>> {
        let fingerprint = access()?.fingerprint;
        let state = self.lock();
        (state.fingerprint == Some(fingerprint) && !state.remote.scope.is_empty())
            .then(|| state.remote.clone())
    }
}

impl UserMemoryService {
    pub(in crate::user_memory) fn account_setting(&self, key: &str) -> String {
        match &self.account.partition {
            Some(scope) => format!("{key}.{scope}"),
            None => key.into(),
        }
    }
    pub(in crate::user_memory) fn account_scope(&self) -> Result<String, AppCommandError> {
        self.require_current_root()?;
        if !self.account.bound.load(Ordering::Acquire) {
            return Ok(String::new());
        }
        let state = self.account.lock();
        if state.scope.is_empty() {
            return Err(expired());
        }
        Ok(state.scope.clone())
    }
    fn account_visible(&self) -> Option<Arc<Snapshot>> {
        let fingerprint = access()?.fingerprint;
        let state = self.account.lock();
        if state.fingerprint != Some(fingerprint) {
            return None;
        }
        state.visible.clone()
    }
    pub(in crate::user_memory) fn account_target(
        &self,
    ) -> Result<Option<Arc<Self>>, AppCommandError> {
        if !self.account.bound.load(Ordering::Acquire) {
            if self
                .resolved_root()
                .is_ok_and(|r| r.join(OWNER_FILE).try_exists().unwrap_or(true))
            {
                self.account.bound.store(true, Ordering::Release);
            } else {
                return Ok(None);
            }
        }
        let auth = access().ok_or_else(expired)?;
        let state = self.account.lock();
        if state.fingerprint != Some(auth.fingerprint) || auth.cancel.is_cancelled() {
            return Err(expired());
        }
        Ok(state.other.clone())
    }
    pub(in crate::user_memory) fn require_current_root(&self) -> Result<(), AppCommandError> {
        if self.account_target()?.is_some() {
            return Err(expired());
        }
        Ok(())
    }
    pub(in crate::user_memory) fn start_account_memory(self: &Arc<Self>) {
        if self.account.started.swap(true, Ordering::AcqRel) {
            return;
        }
        if self
            .resolved_root()
            .is_ok_and(|root| root.join(OWNER_FILE).try_exists().unwrap_or(true))
        {
            self.account.bound.store(true, Ordering::Release);
        }
        let service = Arc::downgrade(self);
        let mut login = events().subscribe();
        let changed = self.account.changed.clone();
        changed.notify_one();
        tokio::spawn(async move {
            loop {
                let prior = access();
                tokio::select! {
                    _=login.changed()=>{if let Some(s)=service.upgrade(){s.account.reset();}},
                    _=changed.notified()=>tokio::time::sleep(DEBOUNCE).await,
                    _=tokio::time::sleep(POLL)=>{},
                    _=async{if let Some(a)=prior{a.cancel.cancelled().await}else{std::future::pending::<()>().await}}=>{if let Some(s)=service.upgrade(){s.account.reset();}},
                }
                let Some(current) = service.upgrade() else {
                    break;
                };
                if access().is_none() {
                    current.account.reset();
                    continue;
                }
                if let Err(error) = current.sync_account(None).await {
                    if error.code == crate::app_error::AppErrorCode::Conflict
                        && error.i18n_key.as_deref()
                            != Some(super::authority_export::RESTORE_REQUIRED)
                    {
                        tokio::time::sleep(DEBOUNCE).await;
                        let _ = current.sync_account(None).await;
                    }
                }
            }
        });
    }

    pub async fn account_memory(
        &self,
        action: AccountMemoryAction,
    ) -> Result<serde_json::Value, AppCommandError> {
        let status = match action {
            AccountMemoryAction::Status => self.account_status(),
            AccountMemoryAction::Recent => {
                let active = self.account_target()?;
                return active
                    .as_deref()
                    .unwrap_or(self)
                    .recent_memory_tasks()
                    .await;
            }
            AccountMemoryAction::Graph { document, id } => {
                let target = self.account_target()?;
                return target
                    .as_deref()
                    .unwrap_or(self)
                    .memory_graph(document, &id)
                    .await;
            }
            AccountMemoryAction::Sync => self.sync_account(None).await?,
            action => self.sync_account(Some(action)).await?,
        };
        Ok(serde_json::json!(status))
    }

    fn account_status(&self) -> AccountMemoryStatus {
        let bound = self.account.bound.load(Ordering::Acquire);
        let Some(auth) = access().filter(|auth| !auth.cancel.is_cancelled()) else {
            return AccountMemoryStatus {
                state: "signed_out".into(),
                locked: bound,
                ..Default::default()
            };
        };
        let state = self.account.lock();
        // 选定账号目录后即可对账，首次同步可能正因本地记忆冲突而暂停。
        let locked = bound && state.fingerprint != Some(auth.fingerprint);
        if state.fingerprint.is_some_and(|f| f != auth.fingerprint) || state.status.state.is_empty()
        {
            return AccountMemoryStatus {
                state: "connecting".into(),
                locked,
                ..Default::default()
            };
        }
        let mut status = state.status.clone();
        status.locked = locked;
        status
    }
}
