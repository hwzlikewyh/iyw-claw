use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex as StdMutex, Weak};
use std::time::Instant;

use tokio::sync::{Mutex, Semaphore};

use super::mcp_client::PluginMcpClient;
use super::supervisor::PluginRuntimeSupervisor;
use super::types::{PluginInvokeError, PluginInvokeResult, RuntimeKey, RuntimeLaunchSpec};

const MAX_INSTANCE_CALLS: usize = 4;
const MAX_RUNTIME_INSTANCES: usize = 16;
const QUARANTINE_THRESHOLD: u32 = 3;

pub(super) struct SlotState {
    pub(super) instance: Option<CachedRuntime>,
    pub(super) consecutive_failures: u32,
    pub(super) quarantined: bool,
}

pub(crate) struct RuntimeInstance {
    executor: tokio::runtime::Handle,
    pub(super) client: Arc<PluginMcpClient>,
    pub(super) calls: Arc<Semaphore>,
    pub(super) active_leases: AtomicUsize,
    pub(super) last_used: StdMutex<Instant>,
}

pub(super) enum CachedRuntime {
    Warm(Arc<RuntimeInstance>),
    PageOwned(Weak<RuntimeInstance>),
}

impl CachedRuntime {
    pub(super) fn get(&self) -> Option<Arc<RuntimeInstance>> {
        match self {
            Self::Warm(instance) => Some(instance.clone()),
            Self::PageOwned(instance) => instance.upgrade(),
        }
    }
}

impl PluginRuntimeSupervisor {
    async fn slot_for(&self, key: &RuntimeKey) -> Result<Arc<Mutex<SlotState>>, PluginInvokeError> {
        let mut slots = self.inner.slots.lock().await;
        if !slots.contains_key(key) && slots.len() >= MAX_RUNTIME_INSTANCES {
            // 已关闭的页面只留下弱引用；保留等待启动和隔离中的槽位。
            slots.retain(|_, slot| {
                Arc::strong_count(slot) > 1
                    || slot.try_lock().map_or(true, |state| {
                        state.consecutive_failures != 0
                            || state
                                .instance
                                .as_ref()
                                .and_then(CachedRuntime::get)
                                .is_some()
                    })
            });
            if slots.len() >= MAX_RUNTIME_INSTANCES {
                return Err(PluginInvokeError::before_effect(
                    "plugin_runtime_capacity",
                    "Plugin runtime instance limit reached",
                ));
            }
        }
        Ok(slots
            .entry(key.clone())
            .or_insert_with(|| Arc::new(Mutex::new(SlotState::new())))
            .clone())
    }

    pub(super) async fn ensure_instance(
        &self,
        spec: &RuntimeLaunchSpec,
    ) -> Result<Arc<RuntimeInstance>, PluginInvokeError> {
        self.instance_for_use(spec, false).await
    }

    pub(super) async fn instance_for_use(
        &self,
        spec: &RuntimeLaunchSpec,
        page_owned: bool,
    ) -> Result<Arc<RuntimeInstance>, PluginInvokeError> {
        let slot = self.slot_for(&spec.key).await?;
        let mut state = slot.lock().await;
        if state.quarantined {
            return Err(PluginInvokeError::before_effect(
                "plugin_runtime_quarantined",
                "Plugin runtime requires explicit retry",
            ));
        }
        if let Some(instance) = state.instance.as_ref().and_then(CachedRuntime::get) {
            if !instance.client.is_closed().await {
                if page_owned {
                    state.instance = Some(CachedRuntime::PageOwned(Arc::downgrade(&instance)));
                }
                return Ok(instance);
            }
            state.instance = None;
        }
        let started = tokio::select! {
            _ = self.inner.shutdown.cancelled() => Err(PluginInvokeError::before_effect("plugin_runtime_unavailable", "Plugin runtime is shutting down")),
            _ = super::policy::wait_revoked(spec) => Err(PluginInvokeError::before_effect("plugin_authority_revoked", "Plugin authorization changed during startup")),
            result = PluginMcpClient::start(spec) => result,
        };
        match started {
            Ok(client) => {
                let instance = Arc::new(RuntimeInstance::new(client));
                state.instance = Some(if page_owned {
                    CachedRuntime::PageOwned(Arc::downgrade(&instance))
                } else {
                    CachedRuntime::Warm(instance.clone())
                });
                Ok(instance)
            }
            Err(error) => {
                state.consecutive_failures = state.consecutive_failures.saturating_add(1);
                state.quarantined = state.consecutive_failures >= QUARANTINE_THRESHOLD;
                Err(error)
            }
        }
    }

    pub(super) async fn record_outcome(
        &self,
        key: &RuntimeKey,
        used: &Arc<RuntimeInstance>,
        result: &PluginInvokeResult,
    ) {
        let slot = self.inner.slots.lock().await.get(key).cloned();
        let Some(slot) = slot else {
            return;
        };
        let failed_transport = result
            .as_ref()
            .err()
            .is_some_and(|error| error.code == "plugin_call_failed");
        let client = {
            let mut state = slot.lock().await;
            if !state
                .instance
                .as_ref()
                .and_then(CachedRuntime::get)
                .is_some_and(|current| Arc::ptr_eq(&current, used))
            {
                return;
            }
            if result.is_ok() {
                state.consecutive_failures = 0;
                return;
            }
            if !failed_transport {
                return;
            }
            state.consecutive_failures = state.consecutive_failures.saturating_add(1);
            state.quarantined = state.consecutive_failures >= QUARANTINE_THRESHOLD;
            state
                .instance
                .take()
                .and_then(|cached| cached.get())
                .map(|instance| instance.client.clone())
        };
        if let Some(client) = client {
            client.shutdown().await;
        }
    }
}

pub(super) async fn collect_instances(
    slots: &[Arc<Mutex<SlotState>>],
) -> Vec<Arc<RuntimeInstance>> {
    let mut result = Vec::new();
    for slot in slots {
        if let Some(instance) = slot
            .lock()
            .await
            .instance
            .take()
            .and_then(|cached| cached.get())
        {
            result.push(instance);
        }
    }
    result
}

impl SlotState {
    fn new() -> Self {
        Self {
            instance: None,
            consecutive_failures: 0,
            quarantined: false,
        }
    }
}

impl RuntimeInstance {
    fn new(client: Arc<PluginMcpClient>) -> Self {
        Self {
            executor: tokio::runtime::Handle::current(),
            client,
            calls: Arc::new(Semaphore::new(MAX_INSTANCE_CALLS)),
            active_leases: AtomicUsize::new(0),
            last_used: StdMutex::new(Instant::now()),
        }
    }
}

impl Drop for RuntimeInstance {
    fn drop(&mut self) {
        // 页面和在途调用都已释放引用；沿已有退出流程回收连接及其子进程。
        let client = self.client.clone();
        self.executor.spawn(async move { client.shutdown().await });
    }
}
