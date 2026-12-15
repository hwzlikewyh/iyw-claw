use super::super::structured_file;
use super::{expired, Access, Runtime, UserMemoryService, OWNER_FILE, OWNER_LIMIT};
use crate::app_error::AppCommandError;
use std::sync::{atomic::Ordering, Arc};

impl UserMemoryService {
    pub(super) async fn select_store(
        &self,
        auth: &Access,
        scope: &str,
    ) -> Result<Option<Arc<Self>>, AppCommandError> {
        let _guard = self.io_lock.lock().await;
        if !auth.current() {
            return Err(expired());
        }
        let root = self.resolved_root()?;
        let path = root.to_owned();
        let _file = tokio::task::spawn_blocking(move || super::super::fs::acquire_file_lock(&path))
            .await
            .map_err(|_| AppCommandError::task_execution_failed("账号记忆文件锁不可用"))??;
        let owner = structured_file::read_json_optional::<String>(root, OWNER_FILE, OWNER_LIMIT)?;
        if !auth.current() {
            return Err(expired());
        }
        if let Some(id) = &owner {
            if !super::super::is_lower_hex_string(id, 64) {
                self.account.bound.store(true, Ordering::Release);
                return Err(expired());
            }
        }
        let other = self.store_for_scope(owner, scope)?;
        if !auth.current() {
            return Err(expired());
        }
        self.account.bound.store(true, Ordering::Release);
        if let Some(child) = &other {
            let mut child_state = child.account.lock();

            child_state.fingerprint = Some(auth.fingerprint);
            child_state.scope = scope.into();
        }
        let mut state = self.account.lock();
        if state.fingerprint != Some(auth.fingerprint) {
            *state = super::Session::default();
        }
        if auth.cancel.is_cancelled() || !state.scope.is_empty() && state.scope != scope {
            return Err(expired());
        }
        let fresh = state.fingerprint.is_none();
        state.fingerprint = Some(auth.fingerprint);
        state.scope = scope.into();
        state.other = other.clone();
        drop(state);
        if fresh {
            self.notify_account_ready(other.as_deref());
        }
        Ok(other)
    }

    fn store_for_scope(
        &self,
        owner: Option<String>,
        scope: &str,
    ) -> Result<Option<Arc<Self>>, AppCommandError> {
        let root = self.resolved_root()?;
        Ok(match owner {
            None => {
                std::fs::create_dir_all(root).map_err(AppCommandError::io)?;
                structured_file::write_json_atomic(root, OWNER_FILE, &scope)?;
                None
            }
            Some(id) if id == scope => None,
            Some(_) => {
                let cached = self.account.lock().other.clone();
                if let Some(cached) =
                    cached.filter(|child| child.resolved_root().is_ok_and(|r| r.ends_with(scope)))
                {
                    Some(cached)
                } else {
                    super::super::helpers::reject_symlink(&root.join(".accounts"))?;
                    super::super::helpers::reject_symlink(&root.join(".accounts").join(scope))?;
                    let mut child = Self::new(self.db.clone(), root.join(".accounts").join(scope));
                    child.managed_chat_root = self.managed_chat_root.clone();
                    child.index_refresh_lock = self.index_refresh_lock.clone();
                    child.foreground = self.foreground.clone();
                    child.harvest = self.harvest.clone();
                    child.account = Arc::new(Runtime {
                        changed: self.account.changed.clone(),
                        partition: Some(scope.into()),
                        ..Default::default()
                    });
                    child.account.bound.store(true, Ordering::Release);
                    Some(Arc::new(child))
                }
            }
        })
    }
}
