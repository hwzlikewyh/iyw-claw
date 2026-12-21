use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::engine_prefetch::BrowserEnginePrefetch;
use super::error::{BrowserError, BrowserErrorCode};
use super::manager::BrowserSessionManager;
use super::records::{RuntimeStartDecision, RuntimeTicket};
use super::runtime::{BrowserRuntime, BrowserRuntimeContext};
use super::state::BrowserState;
use super::types::{BrowserCapability, BrowserRuntimeStatus, BrowserStateSnapshot};

impl BrowserSessionManager {
    #[cfg(feature = "tauri-runtime")]
    pub fn new_desktop(
        data_root: PathBuf,
        connections: crate::acp::manager::ConnectionManager,
    ) -> Self {
        let runtime = Arc::new(BrowserRuntime::new(data_root.clone()));
        let mut manager = Self::with_runtime(
            super::engine_settings::lightweight_capability(),
            Some(runtime),
        );
        manager.resource_governor = Some(Arc::new(
            super::resource_gate::BrowserResourceGovernor::new(connections),
        ));
        manager
    }

    pub async fn set_database(&self, database: sea_orm::DatabaseConnection) {
        *self.account_database.write().await = Some(database);
    }

    #[cfg(feature = "tauri-runtime")]
    pub fn schedule_engine_prefetch(&self) {
        if !crate::preferences::load().full_browser_enabled {
            return;
        }
        let prefetch = self.browser_engine_prefetch.clone();
        let manager = self.clone();
        tauri::async_runtime::spawn(async move {
            prefetch.schedule(manager.shutdown_cancellation().await);
        });
    }

    pub async fn refresh_capability(&self) -> BrowserStateSnapshot {
        let _guard = self.tab_open_lock.lock().await;
        self.apply_selected_capability().await;
        self.snapshot().await
    }

    pub(crate) async fn runtime_process_snapshot(
        &self,
    ) -> Option<super::runtime::ManagedBrowserProcessSnapshot> {
        self.runtime.as_ref()?.process_snapshot().await
    }

    #[cfg(feature = "tauri-runtime")]
    pub async fn start_browser_runtime(&self) -> Result<BrowserStateSnapshot, BrowserError> {
        let epoch = self.current_shutdown_epoch();
        let _tab_guard = self.tab_open_lock.lock().await;
        self.ensure_shutdown_epoch(epoch)?;
        if self.apply_selected_capability().await {
            self.start_native_runtime().await?;
            let tab_id = self.state.read().await.tabs.keys().next().cloned();
            if let Some(tab_id) = tab_id {
                self.sync_native_iyw_login(&tab_id).await;
            }
            return Ok(self.snapshot().await);
        }
        let cancellation = self.shutdown_cancellation().await;
        self.ensure_runtime_running(cancellation).await?;
        Ok(self.snapshot().await)
    }

    pub async fn stop_browser_runtime(&self) -> Result<BrowserStateSnapshot, BrowserError> {
        self.stop_browser_runtime_with(|| async { Ok(()) }).await
    }

    pub async fn shutdown(&self) -> Result<(), BrowserError> {
        self.stop_browser_runtime().await.map(|_| ())
    }

    pub async fn stop_browser_runtime_with<F, Fut>(
        &self,
        finalize: F,
    ) -> Result<BrowserStateSnapshot, BrowserError>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<(), BrowserError>>,
    {
        let _shutdown_guard = self.shutdown_lock.lock().await;
        let shutdown_epoch = self.begin_shutdown().await;
        let runtime_result = self.shutdown_resources().await;
        let finalize_result = finalize().await;
        self.finish_shutdown(shutdown_epoch).await;
        let result = runtime_result.and(finalize_result);
        log_shutdown_result(shutdown_epoch, &result);
        result?;
        Ok(self.snapshot().await)
    }

    pub(super) async fn ensure_runtime_running(
        &self,
        cancellation: CancellationToken,
    ) -> Result<BrowserRuntimeContext, BrowserError> {
        let _start_guard = self.runtime_start_lock.lock().await;
        self.ensure_managed_browser_enabled()?;
        let runtime = self.desktop_runtime()?;
        let status = self.state.read().await.runtime.status;
        if status == BrowserRuntimeStatus::Running {
            #[cfg(feature = "tauri-runtime")]
            self.sync_iyw_login().await;
            return runtime.context().await.ok_or_else(runtime_state_mismatch);
        }
        if status == BrowserRuntimeStatus::Failed {
            self.retry_failed_cleanup_before_start(runtime).await?;
        }
        if !self.tabs.is_empty().await {
            return Err(incomplete_tab_cleanup_error());
        }
        let capability = runtime.prepare_for_start(cancellation.clone()).await?;
        self.set_capability(capability).await;
        if let Some(governor) = &self.resource_governor {
            governor.guard_runtime_start(runtime, &cancellation).await?;
        }
        if cancellation.is_cancelled() {
            return Err(BrowserError::shutting_down());
        }
        match self.begin_runtime_start().await? {
            RuntimeStartDecision::AlreadyRunning => {
                runtime.context().await.ok_or_else(runtime_state_mismatch)
            }
            RuntimeStartDecision::Start(ticket) => {
                let result = self
                    .start_runtime_with_ticket(runtime, ticket, cancellation.clone(), None)
                    .await;
                match result {
                    Ok(context) => Ok(context),
                    Err(error) => {
                        self.retry_initial_runtime_start(runtime, cancellation, error)
                            .await
                    }
                }
            }
        }
    }

    async fn retry_initial_runtime_start(
        &self,
        runtime: &Arc<BrowserRuntime>,
        cancellation: CancellationToken,
        error: BrowserError,
    ) -> Result<BrowserRuntimeContext, BrowserError> {
        if !matches!(
            error.code,
            BrowserErrorCode::BrowserRuntimeUnavailable
                | BrowserErrorCode::BrowserRuntimeStartTimeout
                | BrowserErrorCode::BrowserOperationTimeout
        ) {
            return Err(error);
        }
        if cancellation.is_cancelled() {
            return Err(BrowserError::shutting_down());
        }
        let compatibility_args = compatibility_browser_args();
        tracing::warn!(
            target: "iyw_claw_browser",
            error_code = ?error.code,
            compatibility_args = compatibility_args.unwrap_or("none"),
            "browser initial runtime start failed; retrying once in compatibility mode"
        );
        if let Err(cleanup_error) = self.retry_failed_cleanup_before_start(runtime).await {
            tracing::warn!(
                target: "iyw_claw_browser",
                error_code = ?cleanup_error.code,
                "browser initial runtime retry cleanup failed"
            );
            return Err(error);
        }
        let ticket = match self.begin_runtime_start().await? {
            RuntimeStartDecision::AlreadyRunning => {
                return runtime.context().await.ok_or_else(runtime_state_mismatch);
            }
            RuntimeStartDecision::Start(ticket) => ticket,
        };
        self.start_runtime_with_ticket(runtime, ticket, cancellation, compatibility_args)
            .await
    }

    pub(super) async fn begin_shutdown(&self) -> u64 {
        let shutdown_epoch = self
            .shutdown_epoch
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel)
            .saturating_add(1);
        self.shutdown_cancellation.lock().await.cancel();
        tracing::info!(
            target: "iyw_claw_browser",
            shutdown_epoch,
            "browser shutdown started"
        );
        shutdown_epoch
    }

    pub(super) async fn finish_shutdown(&self, shutdown_epoch: u64) {
        *self.shutdown_cancellation.lock().await = CancellationToken::new();
        let finished_epoch = self
            .shutdown_epoch
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel)
            .saturating_add(1);
        debug_assert_eq!(finished_epoch, shutdown_epoch.saturating_add(1));
    }

    async fn shutdown_resources(&self) -> Result<(), BrowserError> {
        #[cfg(feature = "tauri-runtime")]
        self.obscura.clear().await;
        self.close_all_controls().await;
        self.stop_cdp_observer().await;
        let _tab_guard = self.tab_open_lock.lock().await;
        let _start_guard = self.runtime_start_lock.lock().await;
        self.stop_runtime_state_and_resources().await
    }

    pub(super) async fn stop_runtime_state_and_resources(&self) -> Result<(), BrowserError> {
        let Some(runtime) = &self.runtime else {
            self.agent_turn_leases.clear().await;
            return Ok(());
        };
        let state_transitioned = self.state.write().await.begin_runtime_stop();
        let result = self.stop_runtime_resources(runtime).await;
        if state_transitioned {
            let failure_code = result
                .as_ref()
                .err()
                .map(|error| format!("{:?}", error.code));
            self.state.write().await.finish_runtime_stop(failure_code);
        }
        self.agent_turn_leases.clear().await;
        result
    }

    async fn stop_runtime_resources(&self, runtime: &BrowserRuntime) -> Result<(), BrowserError> {
        self.stop_cdp_observer().await;
        self.stop_runtime_owners(runtime).await
    }

    async fn stop_runtime_owners(&self, runtime: &BrowserRuntime) -> Result<(), BrowserError> {
        #[cfg(feature = "tauri-runtime")]
        if self.native.app.get().is_some() {
            self.native
                .command("", "close_all", serde_json::json!({}))
                .await?;
        }
        let (_, tabs_result) = tokio::join!(self.streams.close_all(), self.shutdown_tabs());
        let runtime_result = runtime.stop().await;
        let tabs_result = if tabs_result.is_err() && runtime_result.is_ok() {
            self.finish_shutdown_tabs_after_runtime().await
        } else {
            tabs_result
        };
        tabs_result.and(runtime_result)
    }

    async fn retry_failed_cleanup_before_start(
        &self,
        runtime: &BrowserRuntime,
    ) -> Result<(), BrowserError> {
        self.cancel_cdp_observer_without_wait().await;
        let result = self.stop_runtime_owners(runtime).await;
        let runtime_stopped = runtime.context().await.is_none();
        let failure_code = result
            .as_ref()
            .err()
            .map(|error| format!("{:?}", error.code));
        self.state.write().await.finish_runtime_stop(failure_code);
        if result.is_err() && runtime_stopped {
            tracing::warn!(
                target: "iyw_claw_browser",
                "browser cleanup had retained owners; allowing runtime restart"
            );
            return Ok(());
        }
        result
    }

    pub(super) async fn is_failed_runtime_generation(&self, generation: u64) -> bool {
        let state = self.state.read().await;
        state.runtime.generation == generation
            && state.runtime.status == BrowserRuntimeStatus::Failed
    }

    #[cfg(feature = "tauri-runtime")]
    pub(super) fn with_runtime(
        capability: BrowserCapability,
        runtime: Option<Arc<BrowserRuntime>>,
    ) -> Self {
        Self {
            managed_browser_enabled: Arc::new(std::sync::atomic::AtomicBool::new(
                crate::preferences::load()
                    .builtin_browser_enabled
                    .unwrap_or(true),
            )),
            browser_visibility_lock: Arc::new(tokio::sync::Mutex::new(())),
            state: Arc::new(tokio::sync::RwLock::new(BrowserState::new(capability))),
            controls: Arc::new(tokio::sync::Mutex::new(std::collections::HashMap::new())),
            user_action_requests: Arc::new(tokio::sync::Mutex::new(
                std::collections::BTreeMap::new(),
            )),
            window_open_requests: Arc::new(tokio::sync::Mutex::new(
                std::collections::BTreeMap::new(),
            )),
            window_close_requests: Arc::new(tokio::sync::Mutex::new(
                std::collections::BTreeMap::new(),
            )),
            preserved_host_closures: Arc::new(tokio::sync::Mutex::new(
                std::collections::HashSet::new(),
            )),
            snapshot_revision: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            shutdown_lock: Arc::new(tokio::sync::Mutex::new(())),
            shutdown_cancellation: Arc::new(tokio::sync::Mutex::new(
                tokio_util::sync::CancellationToken::new(),
            )),
            runtime_start_lock: Arc::new(tokio::sync::Mutex::new(())),
            tab_open_lock: Arc::new(tokio::sync::Mutex::new(())),
            shutdown_epoch: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            runtime,
            native: Arc::new(super::native::NativeBrowser::default()),
            obscura: Arc::new(super::obscura::ObscuraRoutes::default()),
            resource_governor: None,
            tabs: Arc::new(super::tabs::BrowserTabRegistry::default()),
            tab_cleanups: Arc::new(
                super::tab_cleanup_registry::PendingTabCleanupRegistry::default(),
            ),
            streams: Arc::new(super::stream::BrowserStreamRegistry::default()),
            observer: Arc::new(tokio::sync::Mutex::new(None)),
            agent_turn_leases: Arc::new(super::agent_turn_leases::AgentTurnLeaseRegistry::default()),
            runtime_recoveries: Arc::new(tokio::sync::Mutex::new(std::collections::HashSet::new())),
            browser_engine_prefetch: BrowserEnginePrefetch::new(PathBuf::new()),
            account_database: Arc::new(tokio::sync::RwLock::new(None)),
        }
    }

    pub(super) fn desktop_runtime(&self) -> Result<&Arc<BrowserRuntime>, BrowserError> {
        self.runtime.as_ref().ok_or_else(|| {
            BrowserError::new(
                BrowserErrorCode::BrowserUnsupportedRuntime,
                "The shared browser is unavailable in this runtime",
            )
        })
    }

    pub(super) async fn start_runtime_with_ticket(
        &self,
        runtime: &Arc<BrowserRuntime>,
        ticket: RuntimeTicket,
        cancellation: CancellationToken,
        browser_args: Option<&str>,
    ) -> Result<BrowserRuntimeContext, BrowserError> {
        if let Err(error) = self.ensure_managed_browser_enabled() {
            self.fail_runtime_start(&ticket, "BROWSER_DISABLED".to_string())
                .await?;
            return Err(error);
        }
        match runtime
            .start(ticket.generation, cancellation.clone(), browser_args)
            .await
        {
            Ok(context) => match self
                .start_cdp_observer(&context, cancellation.clone())
                .await
            {
                Err(error) => {
                    let _ = runtime.stop().await;
                    let _ = self
                        .fail_runtime_start(&ticket, format!("{:?}", error.code))
                        .await;
                    Err(error)
                }
                Ok(()) if cancellation.is_cancelled() => {
                    self.stop_cdp_observer().await;
                    let _ = runtime.stop().await;
                    let error = BrowserError::shutting_down();
                    let _ = self
                        .fail_runtime_start(&ticket, format!("{:?}", error.code))
                        .await;
                    Err(error)
                }
                Ok(()) => {
                    if let Err(error) = self.restore_cookies_to_full().await {
                        *self.native.full_error.lock().await =
                            Some("跨内核 Cookie 同步未完成；完整浏览器仍可使用".to_string());
                        tracing::warn!(
                            target: "iyw_claw_browser",
                            error_code = ?error.code,
                            "browser cookie transfer failed; continuing runtime start"
                        );
                    }
                    #[cfg(feature = "tauri-runtime")]
                    self.sync_iyw_login().await;
                    match self.complete_runtime_start(&ticket).await {
                        Ok(()) => {
                            self.spawn_runtime_watcher(Arc::clone(runtime), context.generation)
                                .await;
                            Ok(context)
                        }
                        Err(error) => {
                            self.stop_cdp_observer().await;
                            let _ = runtime.stop().await;
                            Err(error)
                        }
                    }
                }
            },
            Err(error) => {
                runtime.invalidate_dependencies().await;
                let _ = self
                    .fail_runtime_start(&ticket, format!("{:?}", error.code))
                    .await;
                Err(error)
            }
        }
    }

    async fn spawn_runtime_watcher(&self, runtime: Arc<BrowserRuntime>, generation: u64) {
        let Some(watch) = runtime.take_exit_watch(generation).await else {
            return;
        };
        let manager = self.clone();
        tokio::spawn(async move {
            let Some(exited_generation) = watch.wait().await else {
                return;
            };
            let accepted = manager
                .record_runtime_exit(exited_generation, "BROWSER_RUNTIME_UNAVAILABLE".to_string())
                .await;
            if accepted
                && manager
                    .cleanup_runtime_exit(&runtime, exited_generation)
                    .await
            {
                manager.schedule_recovery(runtime, exited_generation);
            }
        });
    }
}

#[cfg(target_os = "windows")]
fn compatibility_browser_args() -> Option<&'static str> {
    Some("--disable-gpu,--do-not-de-elevate")
}

#[cfg(not(target_os = "windows"))]
fn compatibility_browser_args() -> Option<&'static str> {
    None
}

fn log_shutdown_result(shutdown_epoch: u64, result: &Result<(), BrowserError>) {
    match result {
        Ok(()) => tracing::info!(
            target: "iyw_claw_browser",
            shutdown_epoch,
            "browser shutdown completed"
        ),
        Err(error) => tracing::error!(
            target: "iyw_claw_browser",
            shutdown_epoch,
            error_code = ?error.code,
            error = %error,
            "browser shutdown failed"
        ),
    }
}

fn runtime_state_mismatch() -> BrowserError {
    BrowserError::new(
        BrowserErrorCode::BrowserInternal,
        "The browser runtime state is inconsistent",
    )
}

fn incomplete_tab_cleanup_error() -> BrowserError {
    BrowserError::new(
        BrowserErrorCode::BrowserShuttingDown,
        "The previous browser tabs are still being cleaned up",
    )
    .retryable(true)
}
