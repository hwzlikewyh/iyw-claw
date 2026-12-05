use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::{Mutex, Semaphore};
use tokio_util::sync::CancellationToken;

use super::supervisor_instances::{collect_instances, SlotState};
pub(super) use super::supervisor_instances::CachedRuntime;
pub(crate) use super::supervisor_instances::RuntimeInstance;
use super::types::{PluginInvokeError, PluginInvokeResult, RuntimeKey, RuntimeLaunchSpec};
use rmcp::model::ReadResourceResult;

const MAX_GLOBAL_CALLS: usize = 32;
const RESOURCE_TIMEOUT: Duration = Duration::from_secs(120);
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct PluginRuntimeSupervisor {
    pub(super) inner: Arc<SupervisorInner>,
}

pub(super) struct SupervisorInner {
    pub(super) slots: Mutex<BTreeMap<RuntimeKey, Arc<Mutex<SlotState>>>>,
    pub(super) global_calls: Arc<Semaphore>,
    pub(super) shutdown: CancellationToken,
    pub(super) quiescing: AtomicBool,
    pub(super) shutdown_lock: Mutex<()>,
}

impl PluginRuntimeSupervisor {
    pub fn new() -> Self {
        let inner = Arc::new(SupervisorInner {
            slots: Mutex::new(BTreeMap::new()),
            global_calls: Arc::new(Semaphore::new(MAX_GLOBAL_CALLS)),
            shutdown: CancellationToken::new(),
            quiescing: AtomicBool::new(false),
            shutdown_lock: Mutex::new(()),
        });
        super::reaper::spawn(&inner);
        Self { inner }
    }

    pub async fn invoke(
        &self,
        spec: RuntimeLaunchSpec,
        call: super::types::PluginRuntimeCall,
    ) -> PluginInvokeResult {
        let super::types::PluginRuntimeCall { tool_name, arguments, conversation_id, cancellation, authority_cancellation } = call;
        self.ensure_accepting(&cancellation, &authority_cancellation)?;
        let call_timeout = super::native_compat::tool_timeout(&spec)?;
        let instance = self.ensure_instance(&spec).await?;
        let permits = super::lease::acquire(&self.inner.global_calls, &instance).await?;
        self.ensure_accepting(&cancellation, &authority_cancellation)?;
        super::authentication::require(&instance.client,&spec,&tool_name).await?;
        self.ensure_accepting(&cancellation, &authority_cancellation)?;
        if !super::policy::authority_current(&spec).await {
            return Err(PluginInvokeError::before_effect("plugin_authority_revoked", "Plugin authorization changed before dispatch"));
        }
        let call = instance.client.call_tool_scoped(tool_name, arguments, conversation_id);
        let result = tokio::select! {
            _ = cancellation.cancelled() => Err(PluginInvokeError::after_dispatch(
                "plugin_call_cancelled", "Plugin call was cancelled after dispatch",
            )),
            _ = authority_cancellation.cancelled() => Err(PluginInvokeError::after_dispatch(
                "plugin_authority_revoked", "Plugin authority was revoked after dispatch",
            )),
            result = tokio::time::timeout(call_timeout, call) => match result {
                Ok(result) => result,
                Err(_) => Err(PluginInvokeError::after_dispatch(
                    "plugin_call_timeout", "Plugin call timed out after dispatch",
                )),
            }
        };
        drop(permits);
        self.record_outcome(&spec.key, &instance, &result).await;
        if !super::policy::authority_current(&spec).await {
            return Err(PluginInvokeError::after_dispatch("plugin_authority_revoked", "Plugin authorization changed after dispatch; do not retry automatically"));
        }
        result
    }

    pub async fn retry_quarantined(&self, key: &RuntimeKey) -> bool {
        let slot = self.inner.slots.lock().await.get(key).cloned();
        let Some(slot) = slot else {
            return false;
        };
        let mut state = slot.lock().await;
        state.quarantined = false;
        state.consecutive_failures = 0;
        true
    }

    pub async fn read_resource(
        &self,
        spec: RuntimeLaunchSpec,
        uri: String,
        cancellation: CancellationToken,
        authority_cancellation: CancellationToken,
    ) -> Result<ReadResourceResult, PluginInvokeError> {
        self.read_resource_for_use(spec, uri, (cancellation, authority_cancellation), false)
            .await.map(|(resource, _)| resource)
    }

    pub(super) async fn read_resource_for_use(
        &self,
        spec: RuntimeLaunchSpec,
        uri: String,
        tokens: (CancellationToken, CancellationToken),
        page_owned: bool,
    ) -> Result<(ReadResourceResult, Arc<RuntimeInstance>), PluginInvokeError> {
        let (cancellation, authority_cancellation) = tokens;
        self.ensure_accepting(&cancellation, &authority_cancellation)?;
        let instance = self.instance_for_use(&spec, page_owned).await?;
        let permits = super::lease::acquire(&self.inner.global_calls, &instance).await?;
        self.ensure_accepting(&cancellation, &authority_cancellation)?;
        if !super::policy::authority_current(&spec).await {
            return Err(PluginInvokeError::before_effect("plugin_authority_revoked", "Plugin authorization changed before resource access"));
        }
        let result = tokio::select! {
            _ = cancellation.cancelled() => Err(PluginInvokeError::after_dispatch(
                "plugin_resource_cancelled", "Plugin resource read was cancelled",
            )),
            _ = authority_cancellation.cancelled() => Err(PluginInvokeError::after_dispatch(
                "plugin_authority_revoked", "Plugin authority was revoked",
            )),
            result = tokio::time::timeout(RESOURCE_TIMEOUT, instance.client.read_resource(uri)) =>
                result.map_err(|_| PluginInvokeError::after_dispatch(
                    "plugin_resource_timeout", "Plugin resource read timed out",
                ))?,
        };
        drop(permits);
        if !super::policy::authority_current(&spec).await {
            return Err(PluginInvokeError::after_dispatch("plugin_authority_revoked", "Plugin authorization changed while reading the resource"));
        }
        result.map(|resource| (resource, instance))
    }

    pub async fn shutdown(&self) {
        self.inner.quiescing.store(true, Ordering::Release);
        self.inner.shutdown.cancel();
        let _guard = self.inner.shutdown_lock.lock().await;
        let slots = self
            .inner
            .slots
            .lock()
            .await
            .values()
            .cloned()
            .collect::<Vec<_>>();
        let instances = collect_instances(&slots).await;
        let deadline = Instant::now() + DRAIN_TIMEOUT;
        while instances
            .iter()
            .any(|instance| instance.active_leases.load(Ordering::Acquire) > 0)
            && Instant::now() < deadline
        {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        for instance in instances {
            instance.client.shutdown().await;
        }
        self.inner.slots.lock().await.clear();
    }

    pub async fn stop_plugin(&self, plugin_slug: &str) {
        self.stop_plugin_version(plugin_slug, None).await;
    }

    pub async fn stop_plugin_version(&self, plugin_slug: &str, plugin_version: Option<&str>) {
        let slots = {
            let mut values = self.inner.slots.lock().await;
            let keys = values
                .keys()
                .filter(|key| {
                    key.plugin_slug == plugin_slug
                        && plugin_version.is_none_or(|version| key.plugin_version == version)
                })
                .cloned()
                .collect::<Vec<_>>();
            keys.into_iter()
                .filter_map(|key| values.remove(&key))
                .collect::<Vec<_>>()
        };
        let instances = collect_instances(&slots).await;
        let deadline = Instant::now() + DRAIN_TIMEOUT;
        while instances
            .iter()
            .any(|instance| instance.active_leases.load(Ordering::Acquire) > 0)
            && Instant::now() < deadline
        {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        for instance in instances {
            instance.client.shutdown().await;
        }
    }

    pub async fn has_active_leases(&self, plugin_slug: &str, plugin_version: Option<&str>) -> bool {
        let slots = self
            .inner
            .slots
            .lock()
            .await
            .iter()
            .filter(|(key, _)| {
                key.plugin_slug == plugin_slug
                    && plugin_version.is_none_or(|version| key.plugin_version == version)
            })
            .map(|(_, slot)| slot.clone())
            .collect::<Vec<_>>();
        for slot in slots {
            let state = slot.lock().await;
            if state
                .instance
                .as_ref()
                .and_then(CachedRuntime::get)
                .is_some_and(|instance| instance.active_leases.load(Ordering::Acquire) > 0)
            {
                return true;
            }
        }
        false
    }

    fn ensure_accepting(
        &self,
        cancellation: &CancellationToken,
        authority_cancellation: &CancellationToken,
    ) -> Result<(), PluginInvokeError> {
        if self.inner.quiescing.load(Ordering::Acquire)
            || cancellation.is_cancelled()
            || authority_cancellation.is_cancelled()
        {
            return Err(PluginInvokeError::before_effect(
                "plugin_runtime_unavailable",
                "Plugin runtime is not accepting calls",
            ));
        }
        Ok(())
    }
}

impl Default for PluginRuntimeSupervisor {
    fn default() -> Self {
        Self::new()
    }
}
