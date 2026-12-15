use super::super::{
    clear::{ClearUserMemoryRequest, ClearUserMemoryScope},
    helpers::conflict,
};
use super::{protocol::Ledger, UserMemoryService};
use crate::app_error::AppCommandError;

impl UserMemoryService {
    pub(in crate::user_memory) fn prepare_cloud_clear(
        &self,
        request: &ClearUserMemoryRequest,
    ) -> Result<Option<Ledger>, AppCommandError> {
        let Some(version) = &request.cloud_version else {
            return Ok(None);
        };
        let snapshot = self
            .account
            .data()
            .filter(|snapshot| &snapshot.version == version)
            .ok_or_else(|| conflict("云端记忆已变化，请刷新后再清空"))?;
        let mut ledger = self.read_ledger()?;
        if ledger.scope != snapshot.scope || ledger.generation != *version {
            return Err(conflict("云端记忆已变化，请刷新后再清空"));
        }
        for item in &snapshot.items {
            if request.scope == ClearUserMemoryScope::All
                || item.provisional
                || request.scope.documents().contains(&item.document())
            {
                ledger.pending.insert(item.key.clone());
            }
        }
        Ok(Some(ledger))
    }

    pub(in crate::user_memory) fn record_cloud_clear(
        &self,
        withdrawal: Option<Ledger>,
    ) -> Result<usize, AppCommandError> {
        let Some(ledger) = withdrawal else {
            return Ok(0);
        };
        if ledger.pending.is_empty() {
            return Ok(0);
        }
        self.store_ledger(&ledger).map_err(|_| {
            AppCommandError::task_execution_failed("本机已清空，云端撤回未保存，请重新同步后重试")
        })?;
        let mut state = self.account.lock();
        if state.scope == ledger.scope {
            if let Some(data) = &mut state.visible {
                std::sync::Arc::make_mut(data)
                    .items
                    .retain(|item| !ledger.pending.contains(&item.key));
            }
            state.status.pending = ledger.pending.len();
        }
        self.account.changed.notify_one();
        Ok(ledger.pending.len())
    }
}
