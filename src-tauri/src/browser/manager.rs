use std::collections::HashMap;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use std::collections::{BTreeMap, HashSet};
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use std::path::PathBuf;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use tokio::sync::{Mutex, RwLock};
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use tokio_util::sync::CancellationToken;

#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use super::agent_turn_leases::AgentTurnLeaseRegistry;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use super::agent_window::{PendingWindowClose, PendingWindowOpen};
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use super::cdp_observer::CdpObserverHandle;
use super::control::ControlGate;
use super::control_lease::AgentControlLease;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use super::engine_prefetch::BrowserEnginePrefetch;
use super::error::BrowserError;
use super::records::{RuntimeStartDecision, RuntimeTicket, TabTicket};
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use super::runtime::BrowserRuntime;
use super::state::BrowserState;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use super::stream::BrowserStreamRegistry;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use super::tab_cleanup_registry::PendingTabCleanupRegistry;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use super::tabs::BrowserTabRegistry;
use super::types::{BrowserCapability, BrowserStateSnapshot};
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use super::user_action::PendingUserAction;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
use super::user_control_lease::UserControlLease;

#[derive(Debug, Clone)]
pub struct BrowserSessionManager {
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) managed_browser_enabled: Arc<AtomicBool>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) browser_visibility_lock: Arc<Mutex<()>>,
    pub(super) state: Arc<RwLock<BrowserState>>,
    pub(super) controls: Arc<Mutex<HashMap<String, ControlGate>>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) user_action_requests: Arc<Mutex<BTreeMap<String, PendingUserAction>>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) window_open_requests: Arc<Mutex<BTreeMap<String, PendingWindowOpen>>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) window_close_requests: Arc<Mutex<BTreeMap<String, PendingWindowClose>>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) preserved_host_closures: Arc<Mutex<HashSet<String>>>,
    pub(super) snapshot_revision: Arc<AtomicU64>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) shutdown_lock: Arc<Mutex<()>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) shutdown_cancellation: Arc<Mutex<CancellationToken>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) runtime_start_lock: Arc<Mutex<()>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) tab_open_lock: Arc<Mutex<()>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) shutdown_epoch: Arc<AtomicU64>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) runtime: Option<Arc<BrowserRuntime>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) native: Arc<super::native::NativeBrowser>,
    #[cfg(feature = "tauri-runtime")]
    pub(super) obscura: Arc<super::obscura::ObscuraRoutes>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) resource_governor: Option<Arc<super::resource_gate::BrowserResourceGovernor>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) tabs: Arc<BrowserTabRegistry>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) tab_cleanups: Arc<PendingTabCleanupRegistry>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) streams: Arc<BrowserStreamRegistry>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) observer: Arc<Mutex<Option<CdpObserverHandle>>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) agent_turn_leases: Arc<AgentTurnLeaseRegistry>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) runtime_recoveries: Arc<Mutex<HashSet<u64>>>,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) browser_engine_prefetch: BrowserEnginePrefetch,
    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) account_database: Arc<RwLock<Option<sea_orm::DatabaseConnection>>>,
}

impl BrowserSessionManager {
    pub fn new(capability: BrowserCapability) -> Self {
        Self {
            #[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
            managed_browser_enabled: Arc::new(AtomicBool::new(true)),
            #[cfg(feature = "tauri-runtime")]
            managed_browser_enabled: Arc::new(AtomicBool::new(
                crate::preferences::load()
                    .builtin_browser_enabled
                    .unwrap_or(true),
            )),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            browser_visibility_lock: Arc::new(Mutex::new(())),
            state: Arc::new(RwLock::new(BrowserState::new(capability))),
            controls: Arc::new(Mutex::new(HashMap::new())),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            user_action_requests: Arc::new(Mutex::new(BTreeMap::new())),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            window_open_requests: Arc::new(Mutex::new(BTreeMap::new())),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            window_close_requests: Arc::new(Mutex::new(BTreeMap::new())),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            preserved_host_closures: Arc::new(Mutex::new(HashSet::new())),
            snapshot_revision: Arc::new(AtomicU64::new(0)),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            shutdown_lock: Arc::new(Mutex::new(())),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            shutdown_cancellation: Arc::new(Mutex::new(CancellationToken::new())),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            runtime_start_lock: Arc::new(Mutex::new(())),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            tab_open_lock: Arc::new(Mutex::new(())),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            shutdown_epoch: Arc::new(AtomicU64::new(0)),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            runtime: None,
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            native: Arc::new(super::native::NativeBrowser::default()),
            #[cfg(feature = "tauri-runtime")]
            obscura: Arc::new(super::obscura::ObscuraRoutes::default()),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            resource_governor: None,
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            tabs: Arc::new(BrowserTabRegistry::default()),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            tab_cleanups: Arc::new(PendingTabCleanupRegistry::default()),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            streams: Arc::new(BrowserStreamRegistry::default()),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            observer: Arc::new(Mutex::new(None)),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            agent_turn_leases: Arc::new(AgentTurnLeaseRegistry::default()),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            runtime_recoveries: Arc::new(Mutex::new(HashSet::new())),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            browser_engine_prefetch: BrowserEnginePrefetch::new(PathBuf::new()),
            #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
            account_database: Arc::new(RwLock::new(None)),
        }
    }

    pub async fn set_capability(&self, capability: BrowserCapability) {
        self.state.write().await.set_capability(capability);
    }

    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) fn current_shutdown_epoch(&self) -> u64 {
        self.shutdown_epoch.load(Ordering::Acquire)
    }

    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) fn ensure_shutdown_epoch(&self, observed: u64) -> Result<(), BrowserError> {
        if observed % 2 == 0 && self.current_shutdown_epoch() == observed {
            return Ok(());
        }
        Err(BrowserError::new(
            super::error::BrowserErrorCode::BrowserCancelled,
            "The browser closed while the tab was waiting to open",
        ))
    }

    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) async fn shutdown_cancellation(&self) -> CancellationToken {
        self.shutdown_cancellation.lock().await.clone()
    }

    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub async fn run_browser_window_creation<T, F>(&self, create: F) -> Result<T, BrowserError>
    where
        T: Send,
        F: FnOnce() -> Result<T, BrowserError> + Send,
    {
        let epoch = self.current_shutdown_epoch();
        let _guard = self.tab_open_lock.lock().await;
        self.ensure_shutdown_epoch(epoch)?;
        create()
    }

    pub async fn snapshot(&self) -> BrowserStateSnapshot {
        let mut snapshot = {
            let state = self.state.read().await;
            let mut snapshot = state.snapshot();
            snapshot.state_revision = self
                .snapshot_revision
                .fetch_add(1, Ordering::AcqRel)
                .saturating_add(1);
            snapshot
        };
        let controls: Vec<(String, ControlGate)> = {
            let controls = self.controls.lock().await;
            controls
                .iter()
                .map(|(id, gate)| (id.clone(), gate.clone()))
                .collect()
        };
        for (tab_id, gate) in controls {
            if let Some(tab) = snapshot
                .tabs
                .iter_mut()
                .find(|tab| tab.browser_tab_id == tab_id)
            {
                let control = gate.snapshot().await;
                tab.control_status = control.status;
                tab.generations.control_epoch = control.epoch;
            }
        }
        #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
        {
            snapshot.user_action_requests = self
                .user_action_requests
                .lock()
                .await
                .values()
                .map(|request| request.snapshot.clone())
                .collect();
            snapshot.window_open_requests = self
                .window_open_requests
                .lock()
                .await
                .values()
                .map(|request| request.snapshot.clone())
                .collect();
            snapshot.window_close_requests = self
                .window_close_requests
                .lock()
                .await
                .values()
                .map(|request| request.snapshot.clone())
                .collect();
        }
        snapshot
    }

    pub(super) async fn begin_runtime_start(&self) -> Result<RuntimeStartDecision, BrowserError> {
        self.state.write().await.begin_runtime_start()
    }

    pub(super) async fn complete_runtime_start(
        &self,
        ticket: &RuntimeTicket,
    ) -> Result<(), BrowserError> {
        self.state.write().await.complete_runtime_start(ticket)
    }

    pub(super) async fn fail_runtime_start(
        &self,
        ticket: &RuntimeTicket,
        failure_code: impl Into<String>,
    ) -> Result<(), BrowserError> {
        self.state
            .write()
            .await
            .fail_runtime_start(ticket, failure_code)
    }

    pub(super) async fn record_runtime_exit(&self, generation: u64, failure_code: String) -> bool {
        self.state
            .write()
            .await
            .record_runtime_exit(generation, failure_code)
    }

    pub(super) async fn close_all_controls(&self) {
        let controls = {
            let mut controls = self.controls.lock().await;
            controls.drain().map(|(_, gate)| gate).collect::<Vec<_>>()
        };
        for gate in controls {
            gate.close().await;
        }
        #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
        self.cancel_user_action_requests(Vec::new()).await;
        #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
        self.cancel_window_close_requests(Vec::new()).await;
        #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
        self.cancel_window_open_requests(Vec::new()).await;
    }

    pub(super) async fn reset_control(&self, tab_id: &str) {
        let previous = self
            .controls
            .lock()
            .await
            .insert(tab_id.to_string(), ControlGate::new());
        if let Some(previous) = previous {
            previous.close().await;
        }
    }

    pub(super) async fn reserve_tab(
        &self,
        url: String,
        host_id: Option<String>,
    ) -> Result<TabTicket, BrowserError> {
        let ticket = self.state.write().await.reserve_tab(url, host_id)?;
        self.controls
            .lock()
            .await
            .insert(ticket.tab_id.clone(), ControlGate::new());
        Ok(ticket)
    }

    pub(super) async fn commit_tab_live(
        &self,
        ticket: &TabTicket,
        target_id: String,
        title: String,
        url: String,
    ) -> Result<(), BrowserError> {
        self.state
            .write()
            .await
            .commit_tab_live(ticket, target_id, title, url)
    }

    pub(super) async fn rollback_tab(&self, ticket: &TabTicket) -> Result<(), BrowserError> {
        let result = self.state.write().await.rollback_tab(ticket);
        let gate = { self.controls.lock().await.remove(&ticket.tab_id) };
        if let Some(gate) = gate {
            gate.close().await;
        }
        result
    }

    pub(super) async fn begin_tab_close(&self, tab_id: &str) -> Result<TabTicket, BrowserError> {
        let ticket = self.state.write().await.begin_tab_close(tab_id)?;
        if let Some(gate) = self.control_gate(tab_id).await {
            gate.close().await;
        }
        Ok(ticket)
    }

    pub(super) async fn finish_tab_close(&self, ticket: &TabTicket) -> Result<(), BrowserError> {
        let result = self.state.write().await.finish_tab_close(ticket);
        self.controls.lock().await.remove(&ticket.tab_id);
        #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
        self.cancel_user_action_requests(vec![ticket.tab_id.clone()])
            .await;
        #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
        self.cancel_window_close_requests(vec![ticket.tab_id.clone()])
            .await;
        #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
        self.cancel_window_open_requests(vec![ticket.tab_id.clone()])
            .await;
        #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
        self.agent_turn_leases.forget_tab(&ticket.tab_id).await;
        result
    }

    pub async fn record_user_input(
        &self,
        tab_id: &str,
        semantic: bool,
    ) -> Result<(), BrowserError> {
        let gate = self
            .control_gate(tab_id)
            .await
            .ok_or_else(|| BrowserError::tab_not_found(tab_id))?;
        gate.record_user_input(semantic).await;
        Ok(())
    }

    #[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
    pub(super) async fn acquire_user_control(
        &self,
        tab_id: &str,
    ) -> Result<UserControlLease, BrowserError> {
        let gate = self
            .control_gate(tab_id)
            .await
            .ok_or_else(|| BrowserError::tab_not_found(tab_id))?;
        gate.acquire_user().await
    }

    pub async fn set_user_held(&self, tab_id: &str, held: bool) -> Result<(), BrowserError> {
        let gate = self
            .control_gate(tab_id)
            .await
            .ok_or_else(|| BrowserError::tab_not_found(tab_id))?;
        gate.set_user_held(held).await;
        Ok(())
    }

    pub async fn acquire_agent_control(
        &self,
        tab_id: &str,
    ) -> Result<AgentControlLease, BrowserError> {
        let gate = self
            .control_gate(tab_id)
            .await
            .ok_or_else(|| BrowserError::tab_not_found(tab_id))?;
        gate.acquire_agent().await
    }

    pub(super) async fn control_gate(&self, tab_id: &str) -> Option<ControlGate> {
        self.controls.lock().await.get(tab_id).cloned()
    }
}
