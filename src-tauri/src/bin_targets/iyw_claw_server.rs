//! 独立服务和原生工作台共用初始化、唯一的 AppState 与退出清理。
use crate as iyw_claw_lib;
#[path = "server_desktop.rs"]
mod desktop;
pub use desktop::{Desktop, OpenDesktop};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use iyw_claw_lib::app_state::AppState;
use iyw_claw_lib::web::event_bridge::{EventEmitter, WebEventBroadcaster};
use iyw_claw_lib::web::{
    addresses_for_bind, advertise_host, find_static_dir_standalone, persisted_server_token,
    resolve_persisted_server_token, WebServerState,
};

#[cfg(debug_assertions)]
const DEVELOPMENT_ACCESS_TOKEN: &str = "hwz123456";

fn configured_server_token() -> Option<String> {
    let configured = std::env::var("IYW_CLAW_TOKEN")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    if configured.is_some() {
        return configured;
    }
    #[cfg(debug_assertions)]
    {
        tracing::info!("[SERVER] Using the fixed development access token");
        Some(DEVELOPMENT_ACCESS_TOKEN.to_string())
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

pub fn dispatch_early() -> bool {
    if iyw_claw_lib::office_embedded::dispatch_early() { return true; }
    if iyw_claw_lib::internal_xinghe_worker::dispatch_early() {
        return true;
    }
    // Capture our own executable path before anything can rename it (an
    // in-place upgrade swaps the binary mid-run; `current_exe()` would then
    // resolve to a `" (deleted)"` path on Linux). Cheap, single-shot.
    iyw_claw_lib::update::runtime::prime_self_exe();

    // Support --version flag
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return true;
    }

    // `--supervise`: run as the process supervisor that owns the worker's
    // lifecycle (PID 1 in Docker). It spawns `iyw-claw-server` without this
    // flag and relaunches it after an in-place upgrade. Never returns.
    if args.iter().any(|a| a == "--supervise") {
        // This mode never reaches init_server(); install a stderr-only
        // subscriber so the supervisor's diagnostics still reach Docker logs.
        let _log_guard = iyw_claw_lib::logging::init::init_stderr_only();
        iyw_claw_lib::supervise::run();
    }

    // When invoked as a git credential helper (by the script written via
    // `git_credential::create_credential_helper_script`), respond to git's
    // credential protocol on stdin and exit. Mirrors the desktop binary's
    // early-exit in `main.rs` so server deployments don't accidentally try
    // to start a second server instance per `git credential` invocation.
    if args.iter().any(|a| a == "--credential-helper") {
        // Subprocess mode, before init_server(): stderr-only subscriber so
        // helper diagnostics aren't dropped, while stdout stays the git
        // credential protocol channel.
        let _log_guard = iyw_claw_lib::logging::init::init_stderr_only();
        iyw_claw_lib::git_credential::run_credential_helper();
        return true;
    }

    false
}

pub fn run() -> ExitCode {
    if dispatch_early() {
        return ExitCode::SUCCESS;
    }
    start(None)
}

/// 调用前须在创建窗口和线程之前执行 dispatch_early。
pub fn run_desktop(open: OpenDesktop) -> ExitCode {
    crate::update::runtime::mark_desktop_host();
    start(Some(open))
}

fn start(open: Option<OpenDesktop>) -> ExitCode {
    // PATH initialisation MUST happen before the tokio runtime is created.
    // std::env::set_var is not thread-safe (unsafe in Rust edition 2024);
    // #[tokio::main] would spawn worker threads before we reach this point.
    iyw_claw_lib::process::ensure_node_in_path();

    // Resolve and pin `IYW_CLAW_DATA_DIR` before any threads exist.
    //
    // Two things matter here, both single-shot:
    //
    // 1. Absolutize: child processes (notably the credential helper
    //    subprocess invoked by git from inside the user's repo) inherit
    //    the env var and use it via `keyring_store::tokens_file_path` to
    //    find `tokens.json`. A relative `IYW_CLAW_DATA_DIR=data` would
    //    otherwise resolve against git's CWD, not the server's startup
    //    CWD, and the helper would silently miss the token file even
    //    though we found the database.
    //
    // 2. Fill in the default if unset, so every downstream resolver —
    //    `paths::iyw_claw_uploads_root`,
    //    the credential subprocess — converges on the same root the
    //    server itself chose for the database. Without this, a default
    //    deployment (env var unset) puts the DB under
    //    `dirs::data_dir()/iyw-claw` but uploads under `~/.iyw-claw/uploads`,
    //    splitting the persistent surface across two filesystem roots
    //    and silently breaking single-volume backups, container mounts,
    //    and any `file://` URI in session history that points at an
    //    upload.
    //
    // `std::env::set_var` is not thread-safe (unsafe in Rust edition
    // 2024); doing this before the tokio runtime is built guarantees we
    // are still single-threaded.
    let resolved_data_dir = std::env::var("IYW_CLAW_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| default_data_dir());
    let resolved_data_dir = iyw_claw_lib::git_credential::absolutize(&resolved_data_dir);
    std::env::set_var("IYW_CLAW_DATA_DIR", &resolved_data_dir);

    let agent_storage_root = std::env::var_os(iyw_claw_lib::acp::agent_storage::STORAGE_ROOT_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| resolved_data_dir.join("agents"));
    let agent_storage_config =
        iyw_claw_lib::acp::agent_storage::AgentStorageConfig::confirmed(agent_storage_root.clone());
    let agent_storage_paths =
        iyw_claw_lib::acp::agent_storage::AgentStoragePaths::new(agent_storage_root);
    tokio::runtime::Builder::new_current_thread().enable_all().build()
    .expect("Xinghe profile migration executor")
    .block_on(iyw_claw_lib::acp::agent_storage::migrate_legacy_codex_profile(
        &agent_storage_paths,
        &agent_storage_config,
        None,
    ))
    .unwrap_or_else(|error| {
        eprintln!("failed to migrate Xinghe profile directory: {error}");
        std::process::exit(1);
    });
    iyw_claw_lib::acp::agent_storage::activate_startup_profile_env(
        &agent_storage_paths,
        &agent_storage_config,
    );

    // Install the logging subscriber now that IYW_CLAW_DATA_DIR is pinned (the logs
    // dir resolves from it). Doing it here — before the first server diagnostic
    // below — captures even the IYW_CLAW_HOME warning and the FATAL upload-quota
    // abort. Hold the guard for the whole process so buffered file lines flush
    // on a graceful exit.
    let _log_guard = iyw_claw_lib::logging::init::init_server();
    if let Err(error) = tokio::runtime::Builder::new_current_thread().enable_all().build()
        .expect("shared runtime migration executor")
        .block_on(iyw_claw_lib::acp::version_center::prepare_shared_runtime(&resolved_data_dir))
    {
        tracing::error!(error = %error, "[shared-runtime] initialization failed");
        std::process::exit(1);
    }
    if let Err(error) =
        iyw_claw_lib::acp::provider_overlay::enforce_existing_active_provider_overlays()
    {
        tracing::error!("[agent-storage] failed to repair private provider configuration: {error}");
    }

    // `IYW_CLAW_HOME` overrides `IYW_CLAW_DATA_DIR` for uploads inside
    // `paths::IYW_CLAW_*_root` (legacy `~/.iyw-claw/` layout). If both are set
    // and resolve to different roots, the database and uploads land on
    // different filesystems — a silent split. Warn loudly so the
    // operator notices before relying on a backup or volume mount that
    // only covers one of them.
    if let Some(home) = std::env::var_os("IYW_CLAW_HOME").filter(|s| !s.is_empty()) {
        let home_path = iyw_claw_lib::git_credential::absolutize(std::path::Path::new(&home));
        if home_path != resolved_data_dir {
            tracing::warn!(
                "[paths][WARN] IYW_CLAW_HOME ({}) and IYW_CLAW_DATA_DIR ({}) point at different roots. \
                 Uploads follow IYW_CLAW_HOME; the database follows IYW_CLAW_DATA_DIR. \
                 Unset one or align them to avoid split state.",
                home_path.display(),
                resolved_data_dir.display()
            );
        }
    }

    // Strict-mode quota validation runs before any I/O. Failing fast
    // here means a misconfigured strict deployment never reaches the
    // tokio runtime, never binds a port, and never persists config —
    // the operator sees the FATAL line and a clean exit code 2.
    iyw_claw_lib::web::handlers::files::log_upload_quota_config_at_startup();
    if let Err(err) = iyw_claw_lib::web::handlers::files::validate_upload_quota_config() {
        tracing::error!("[uploads][FATAL] {err}; aborting startup.");
        // Return (don't process::exit) so `_log_guard` drops on the way out and
        // flushes the non-blocking file appender before the process ends.
        return ExitCode::from(2);
    }

    // `main` returns the worker's exit code so `_log_guard` drops here — after
    // the runtime finishes — flushing any buffered file logs on a clean exit.
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    if open.is_some() {
        desktop::configure_workers(&mut builder);
    }
    let runtime = builder
        // The embedded Xinghe runtime builds a deep async configuration and
        // app-server startup future; server workers need the same stack budget
        // available to the desktop host thread.
        .thread_stack_size(16 * 1024 * 1024)
        .enable_all()
        .build()
        .expect("Failed to build tokio runtime");
    match open {
        Some(open) => desktop::serve(runtime, open),
        None => runtime.block_on(async_main(None)),
    }
}

async fn async_main(desktop: Option<desktop::Startup>) -> ExitCode {
    // Sweep stale ACP binary cache trash (rename-aside fallback artifacts).
    // Detached OS thread: cannot block startup, panics are caught and dropped,
    // errors are silenced, no subprocesses spawned.
    std::thread::spawn(|| {
        let _ = std::panic::catch_unwind(|| {
            iyw_claw_lib::sweep_acp_binary_trash();
        });
    });

    let port: u16 = std::env::var("IYW_CLAW_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3080);
    let host = if desktop.is_some() {
        "127.0.0.1".to_owned()
    } else {
        std::env::var("IYW_CLAW_HOST").unwrap_or_else(|_| "0.0.0.0".to_string())
    };
    // IYW_CLAW_DATA_DIR was already resolved and absolutized in `main()` so
    // all path resolvers across the process see the same root. Read it
    // back rather than re-deriving the default.
    let data_dir =
        PathBuf::from(std::env::var("IYW_CLAW_DATA_DIR").expect("IYW_CLAW_DATA_DIR set by main()"));
    let static_dir_env = std::env::var("IYW_CLAW_STATIC_DIR").ok();

    let static_dir = find_static_dir_standalone(static_dir_env.as_deref());
    let app_version = env!("CARGO_PKG_VERSION");

    // Staged-upgrade marker lifecycle. The marker is a proof token: it stays on
    // disk for the whole trial window so a second self-update is refused while
    // this freshly-swapped version is still unproven (re-swapping would clobber
    // the only good `.bak` and make a trial-failure rollback restore the
    // unproven version).
    if iyw_claw_lib::update::runtime::is_supervised() {
        // Supervised trial: if this launch is the trial of a freshly-swapped
        // version (marker present), keep the marker until we have stayed up
        // past the trial window — at which point the upgrade is proven and the
        // marker is cleared so future updates are allowed again. The supervisor
        // only peeks at the marker to set probation; clearing is the worker's
        // job. If this version can't survive the window the supervisor rolls it
        // back first (which clears the marker), so this task never fires.
        if iyw_claw_lib::update::install::upgrade_staged() {
            let trial = iyw_claw_lib::update::runtime::upgrade_trial_secs();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(trial)).await;
                let _ = iyw_claw_lib::update::install::take_upgrade_staged();
            });
        }
    } else {
        // Standalone (non-supervised) self-update re-execs this binary in place,
        // with no supervisor and thus no trial/rollback. Clear the marker on
        // startup so a re-exec'd upgrade doesn't leave it behind and block every
        // future update with "already staged".
        let _ = iyw_claw_lib::update::install::take_upgrade_staged();
    }

    // IR-006：更新后的首次启动对比持久区摘要（一次性记录；更新前由
    // `digest::record_before_update` 写入）。
    match iyw_claw_lib::update::digest::verify_after_update(&data_dir).await {
        Ok(Some(comparison)) if comparison.unchanged => {
            tracing::info!(
                before = %comparison.before,
                after = %comparison.after,
                "[app-update] managed-root digest unchanged across update"
            );
        }
        Ok(Some(comparison)) => {
            tracing::error!(
                before = %comparison.before,
                after = %comparison.after,
                "[app-update] managed-root digest CHANGED across update"
            );
        }
        Ok(None) => {}
        Err(error) => {
            tracing::warn!(
                error = %error,
                "[app-update] failed to verify post-update managed-root digest"
            );
        }
    }

    tracing::info!("[SERVER] iyw-claw-server v{}", app_version);
    tracing::info!("[SERVER] Data directory: {}", data_dir.display());
    tracing::info!("[SERVER] Static directory: {}", static_dir.display());

    // Resolve user memory once so restore, settings, context, and tools share
    // one canonical destination for the lifetime of this process.
    let user_memory_resolution = iyw_claw_lib::paths::server_user_memory_root(&data_dir);
    let user_memory_restore_root = user_memory_resolution
        .as_ref()
        .ok()
        .map(|resolved| resolved.path.as_path());
    let database_initialization = iyw_claw_lib::db::init_database_with_restore_state(
        &data_dir,
        app_version,
        user_memory_restore_root,
    )
    .await
    .expect("Failed to initialize database");
    let db = database_initialization.database;
    let restore_memory = database_initialization.restore_memory;

    // Logging phase 2: override the default level from the persisted
    // `logging.level` now that the DB is open. Phase 3 (wiring the emitter)
    // happens once AppState exists, below.
    iyw_claw_lib::logging::init::apply_persisted_level(&db.conn).await;

    // Resolve the access token *after* the DB is up so a generated token can be
    // persisted and reused across restarts (a self-update restart must not
    // rotate it). An empty/whitespace IYW_CLAW_TOKEN is treated as unset.
    let configured_token = if desktop.is_some() {
        std::env::var("IYW_CLAW_TOKEN").ok()
    } else {
        configured_server_token()
    };
    let persisted_token = persisted_server_token(&db.conn).await;
    let mut token_generated = false;
    let token =
        resolve_persisted_server_token(&db.conn, configured_token, &mut token_generated).await;
    let mut legacy_tokens = vec![token.clone()];
    if let Some(persisted) = persisted_token.filter(|persisted| persisted != &token) {
        legacy_tokens.push(persisted);
    }
    iyw_claw_lib::keyring_store::initialize_legacy_server_channel_target_crypto(legacy_tokens);
    if token_generated && desktop.is_none() {
        // Operator-facing startup notice on stderr ONLY: the access token is a
        // bearer credential and must never enter the durable log files or the
        // in-app log viewer. `eprintln!` bypasses the tracing sinks (file +
        // ring buffer); only the local terminal / Docker stderr sees it.
        eprintln!("[SERVER] No IYW_CLAW_TOKEN set; generated an access token (persisted): {token}");
        eprintln!("[SERVER] Pin your own by setting the IYW_CLAW_TOKEN environment variable.");
    }

    // Restore and apply saved system proxy settings before any network operation.
    // reqwest clients (including the LazyLock in check_app_update) cache the proxy
    // config at build time, so this must run before the first one is constructed.
    iyw_claw_lib::init_proxy_from_db(&db.conn).await;
    let pending_activation_started = std::time::Instant::now();
    match iyw_claw_lib::acp::version_center::consume_pending_activations_at_startup(
        &db.conn, &data_dir,
    )
    .await
    {
        Ok(()) => tracing::info!(
            elapsed_ms = pending_activation_started.elapsed().as_millis(),
            "[agent-version-center] startup pending activation pass completed"
        ),
        Err(error) => tracing::warn!(
            elapsed_ms = pending_activation_started.elapsed().as_millis(),
            error = %error,
            "[agent-version-center] startup pending activation pass deferred"
        ),
    }

    // Reclaim orphaned chat scratch dirs (pre-send drafts that never bound to a
    // conversation, plus dirs left behind by deleted chat conversations).
    // Background, non-blocking; failures are logged but non-fatal.
    {
        let gc_conn = db.conn.clone();
        let gc_data_dir = data_dir.clone();
        tokio::spawn(async move {
            match iyw_claw_lib::commands::conversations::gc_orphan_chat_dirs_core(
                &gc_conn,
                &gc_data_dir,
            )
            .await
            {
                Ok(n) if n > 0 => {
                    tracing::info!("[SERVER] chat-dir GC: reclaimed {n} orphan scratch dir(s)")
                }
                Ok(_) => {}
                Err(err) => tracing::error!("[SERVER] chat-dir GC failed: {err}"),
            }
        });
    }

    // Create shared broadcaster + internal ACP event bus.
    let broadcaster = Arc::new(WebEventBroadcaster::new());
    let event_bus_metrics = Arc::new(iyw_claw_lib::acp::EventBusMetrics::default());
    let acp_event_bus = Arc::new(iyw_claw_lib::acp::InternalEventBus::new(
        event_bus_metrics.clone(),
    ));
    let emitter = EventEmitter::web_only(broadcaster.clone(), acp_event_bus.clone());

    // Build AppState
    let connection_manager = iyw_claw_lib::app_state::default_connection_manager();
    let user_memory = Arc::new(
        iyw_claw_lib::user_memory::UserMemoryService::from_resolution(
            db.conn.clone(),
            user_memory_resolution,
        ).with_managed_chat_root(&data_dir),
    );
    user_memory.start_background_workers();
    user_memory.schedule_index_refresh();
    restore_memory.schedule_index_refresh(|| {
        user_memory.schedule_index_refresh();
    });
    connection_manager.install_user_memory(user_memory.clone());
    connection_manager.install_version_center(db.conn.clone(), data_dir.clone());
    let (
        delegation_broker,
        delegation_tokens,
        feedback_config,
        question_config,
        session_info_config,
    ) = iyw_claw_lib::app_state::build_delegation_stack(
        &connection_manager,
        db.conn.clone(),
        data_dir.clone(),
    );
    let agent_catalog = iyw_claw_lib::acp::version_center::CatalogStore::load(&db.conn).await;
    let (capability_policy, capability_policy_refresh) =
        iyw_claw_lib::app_state::build_capability_policy_stack(db.conn.clone()).await;
    iyw_claw_lib::plugin_runtime::global::install_database(db.conn.clone());
    let plugin_registry = iyw_claw_lib::plugin_runtime::registry::PluginRegistry::load(&db.conn)
        .await
        .unwrap_or_else(|error| {
            tracing::error!(error = %error, "[plugin-registry] startup restore failed closed");
            iyw_claw_lib::plugin_runtime::registry::PluginRegistry::default()
        });
    let plugin_registry = iyw_claw_lib::plugin_runtime::registry::install_global(plugin_registry);
    let plugin_supervisor = iyw_claw_lib::plugin_runtime::global::install_supervisor(Arc::new(
        iyw_claw_lib::plugin_runtime::supervisor::PluginRuntimeSupervisor::new(),
    ));
    let plugin_router = iyw_claw_lib::plugin_runtime::router::PluginRouter::new(
        plugin_registry.clone(),
        plugin_supervisor.clone(),
    );
    let plugin_router = iyw_claw_lib::plugin_runtime::global::install_router(plugin_router);
    let plugin_apps = iyw_claw_lib::plugin_runtime::global::install_apps(
        iyw_claw_lib::plugin_runtime::app_host::PluginAppRegistry::default(),
    );
    connection_manager.install_capability_policy(capability_policy.clone());
    let state = Arc::new(AppState {
        computer_tools_config: iyw_claw_lib::acp::computer_tools::ComputerToolsRuntimeConfig::new(),
        computer_service: Arc::new(std::sync::OnceLock::new()),
        db,
        agent_catalog,
        capability_policy,
        capability_policy_refresh,
        plugin_registry,
        plugin_supervisor,
        plugin_router,
        plugin_apps,
        connection_manager,
        terminal_manager: iyw_claw_lib::app_state::default_terminal_manager(),
        event_broadcaster: broadcaster,
        acp_event_bus: acp_event_bus.clone(),
        emitter,
        data_dir,
        web_server_state: WebServerState::new(),
        chat_channel_manager: iyw_claw_lib::app_state::default_chat_channel_manager(),
        workspace_transfer: Arc::new(
            iyw_claw_lib::workspace_transfer::WorkspaceTransferManager::new_from_env(),
        ),
        delegation_broker: delegation_broker.clone(),
        delegation_tokens: delegation_tokens.clone(),
        feedback_config: feedback_config.clone(),
        question_config: question_config.clone(),
        session_info_config: session_info_config.clone(),
        user_memory,
        system_op_lock: iyw_claw_lib::app_state::default_system_op_lock(),
        update_state: iyw_claw_lib::app_state::default_update_state(),
    });

    {
        let catalog = state.agent_catalog.clone();
        let conn = state.db.conn.clone();
        tokio::spawn(async move {
            if let Err(error) = catalog.refresh(&conn).await {
                tracing::info!(
                    error = %error,
                    "[agent-version-center] startup refresh deferred"
                );
            }
        });
    }

    // Logging phase 3: wire the emitter so the Logs viewer's live tail
    // (`logs://appended`) reaches WS clients.
    if let Some(hub) = iyw_claw_lib::logging::hub::log_hub() {
        hub.set_emitter(state.emitter.clone());
    }

    // Apply persisted delegation settings (depth, enabled) before the built-in
    // MCP starts accepting so even the first HTTP request
    // sees the operator's configured behavior. Cancellation is handled
    // out-of-band via MCP `notifications/cancelled` — no broker-side
    // timeout to apply here.
    iyw_claw_lib::commands::delegation::apply_persisted_config(&state.db.conn, &delegation_broker)
        .await;
    iyw_claw_lib::commands::agent_concurrency::apply_persisted_config(
        &state.db.conn,
        &delegation_broker,
    )
    .await;
    // Same for the live-feedback enable flag, so the first HTTP request
    // sees the operator's configured behavior.
    iyw_claw_lib::commands::feedback::apply_persisted_feedback_config(
        &state.db.conn,
        &feedback_config,
    )
    .await;
    // Same for the ask-user-question enable flag.
    iyw_claw_lib::commands::question::apply_persisted_question_config(
        &state.db.conn,
        &question_config,
    )
    .await;
    // Same for the get-session-info enable flag.
    iyw_claw_lib::commands::session_info::apply_persisted_session_info_config(
        &state.db.conn,
        &session_info_config,
    )
    .await;

    iyw_claw_lib::computer::bootstrap::start_server(&state).await;

    // Build process HTTP MCP from the delegation business listener before any
    // Agent-spawning background task starts.
    #[cfg(not(feature = "tauri-runtime"))]
    let browser = iyw_claw_lib::browser::gpui_host::manager(&state);
    #[cfg(feature = "tauri-runtime")]
    let browser: Option<iyw_claw_lib::browser::BrowserSessionManager> = None;
    let listener = iyw_claw_lib::acp::delegation::listener::DelegationListener::new(
        delegation_broker,
        delegation_tokens,
        Arc::new(iyw_claw_lib::acp::manager::ConnectionManagerParentLookup {
            manager: Arc::new(state.connection_manager.clone_ref()),
        }),
        Arc::new(
            iyw_claw_lib::acp::manager::ConnectionManagerFeedbackLookup {
                manager: Arc::new(state.connection_manager.clone_ref()),
            },
        ),
        Arc::new(
            iyw_claw_lib::acp::manager::ConnectionManagerQuestionLookup {
                manager: Arc::new(state.connection_manager.clone_ref()),
            },
        ),
        Arc::new(
            iyw_claw_lib::commands::session_info::DbSessionInfoLookup::new(Arc::new(
                iyw_claw_lib::db::AppDatabase {
                    conn: state.db.conn.clone(),
                },
            )),
        ),
        Arc::new(
            iyw_claw_lib::commands::iyw_account_profile::DbUserProfileAccess::new(
                state.db.conn.clone(),
            ),
        ),
        state.user_memory.clone(),
        Arc::new(
            iyw_claw_lib::commands::task_artifacts::DbTaskArtifactAccess::new(
                Arc::new(iyw_claw_lib::db::AppDatabase {
                    conn: state.db.conn.clone(),
                }),
                state.emitter.clone(),
            ),
        ),
        Arc::new(
            iyw_claw_lib::acp::image_analysis::HostImageAnalysisService::new(
                Arc::new(state.connection_manager.clone_ref()),
                Arc::new(iyw_claw_lib::db::AppDatabase {
                    conn: state.db.conn.clone(),
                }),
            ),
        ),
        Arc::new(
            iyw_claw_lib::acp::audio_transcription::HostAudioTranscriptionService::new(Arc::new(
                iyw_claw_lib::db::AppDatabase {
                    conn: state.db.conn.clone(),
                },
            )),
        ),
        Arc::new(
            iyw_claw_lib::acp::automation_tools::AutomationAgentService::new(
                Arc::new(iyw_claw_lib::db::AppDatabase {
                    conn: state.db.conn.clone(),
                }),
                state.emitter.clone(),
                state.data_dir.clone(),
            ),
        ),
        Arc::new(iyw_claw_lib::acp::channel_tools::ChannelToolService::new(
            Arc::new(iyw_claw_lib::db::AppDatabase {
                conn: state.db.conn.clone(),
            }),
            state.chat_channel_manager.clone_ref(),
        )),
        browser.clone(),
        Arc::new(
            iyw_claw_lib::acp::ConnectionManagerChannelConfirmationLookup {
                manager: Arc::new(state.connection_manager.clone_ref()),
            },
        ),
    );
    let builtin_mcp_service =
        match iyw_claw_lib::acp::builtin_mcp::BuiltinMcpService::start(
            listener,
            state.db.conn.clone(),
            state.connection_manager.clone_ref(),
        )
        .await
        {
            Ok(service) => {
                state
                    .connection_manager
                    .install_builtin_mcp(service.client());
                Some(service)
            }
            Err(error) => {
                tracing::error!(
                    error = %error,
                    "[builtin_mcp] failed to start process HTTP MCP service; HTTP route unavailable"
                );
                None
            }
        };

    // Install bundled expert skills into the central store
    // (`~/.iyw-claw/skills/`). Runs in the background; failures are logged
    // but non-fatal.
    let managed_distribution_db = state.db.conn.clone();
    let system_skills_data_dir = state.data_dir.clone();
    let system_skills_emitter = state.emitter.clone();
    let runtime_prewarm_manager = state.connection_manager.clone_ref();
    let startup_resources = iyw_claw_lib::commands::startup_resources::begin();
    tokio::spawn(async move {
        let report = iyw_claw_lib::commands::experts::ensure_central_experts_installed().await;
        if !report.errors.is_empty() {
            tracing::error!(
                "[Experts] install finished with {} error(s): {:?}",
                report.errors.len(),
                report.errors
            );
        } else {
            tracing::info!(
                "[Experts] install ok: installed={} updated={} pending_review={}",
                report.installed_count,
                report.updated_count,
                report.pending_user_review.len()
            );
        }
        iyw_claw_lib::commands::experts::cleanup_retired_skill_activation_policies(
            &managed_distribution_db,
            &report.retired,
        )
        .await;
        iyw_claw_lib::system_skills::startup_update_core(
            &managed_distribution_db,
            &system_skills_data_dir,
            &system_skills_emitter,
        )
        .await;
        if let Err(error) =
            iyw_claw_lib::commands::acp::reconcile_shared_market_skills(&managed_distribution_db)
                .await
        {
            tracing::warn!("[skills] startup central skill reconcile failed: {error}");
        }
        iyw_claw_lib::commands::skill_market::spawn_background_availability_reconcile(
            managed_distribution_db.clone(),
        );
        iyw_claw_lib::commands::skill_watch::spawn_central_skill_watcher(
            managed_distribution_db.clone(),
        );
        if let Err(error) =
            iyw_claw_lib::commands::managed_skills::reconcile_all_core(&managed_distribution_db)
                .await
        {
            tracing::warn!("[managed-skills] startup reconcile failed: {error}");
        }
        startup_resources.finish(&managed_distribution_db).await;
        if let Err(error) = iyw_claw_lib::commands::managed_skills::reconcile_wecom_unified_core(
            &managed_distribution_db,
        )
        .await
        {
            tracing::warn!("[managed-skills] startup conditional WeCom reconcile failed: {error}");
        }
        let prewarm_started = std::time::Instant::now();
        match runtime_prewarm_manager.prewarm_codex_runtime().await {
            Ok(true) => tracing::info!(
                elapsed_ms = prewarm_started.elapsed().as_millis(),
                "[ACP][startup] Codex runtime Host prewarmed"
            ),
            Ok(false) => {
                tracing::info!("[ACP][startup] Codex runtime Host prewarm disabled")
            }
            Err(error) => tracing::info!(
                elapsed_ms = prewarm_started.elapsed().as_millis(),
                error = %error,
                "[ACP][startup] Codex runtime Host prewarm deferred"
            ),
        }
        if let Err(error) =
            iyw_claw_lib::commands::mcp_sync::reconcile_all_managed_mcp(&managed_distribution_db)
                .await
        {
            tracing::warn!("[managed-mcp] startup reconcile failed: {error}");
        }
        iyw_claw_lib::commands::internet_tools::retire_links().await;
    });

    // Start chat channel background tasks (event subscriber, command dispatcher, scheduler, auto-connect)
    state
        .chat_channel_manager
        .start_background(
            state.event_broadcaster.clone(),
            state.acp_event_bus.clone(),
            state.db.conn.clone(),
            state.data_dir.clone(),
            state.connection_manager.clone_ref(),
            state.emitter.clone(),
        )
        .await;

    // Spawn the LifecycleSubscriber for cross-connection DB writes. The
    // broker is supplied so TurnComplete on a delegation child resolves the
    // parent's pending `delegate_to_agent` tool_use_id and emits
    // `DelegationCompleted`.
    tokio::spawn(iyw_claw_lib::lifecycle_subscriber_task(
        state.db.conn.clone(),
        state.connection_manager.clone_ref(),
        state.chat_channel_manager.clone_ref(),
        state.acp_event_bus.clone(),
        Some(state.delegation_broker.clone()),
        Some(state.user_memory.clone()),
        browser.clone(),
    ));

    // Spawn the idle/stall/capacity sweep. The persisted preference controls
    // normal idle retention, while memory pressure can still reclaim safe
    // sessions. Time-based reclaim is opt-in through
    // `IYW_CLAW_ACP_IDLE_TIMEOUT_SECS`; environment count is only a fallback.
    let idle_timeout = iyw_claw_lib::idle_timeout_from_env();
    let stall_timeout = iyw_claw_lib::prompt_stall_timeout_from_env();
    let max_idle = iyw_claw_lib::max_idle_connections_from_env();
    tokio::spawn(iyw_claw_lib::idle_sweep_task(
        state.connection_manager.clone_ref(),
        state.db.conn.clone(),
        idle_timeout,
        stall_timeout,
        max_idle,
        std::time::Duration::from_secs(iyw_claw_lib::SWEEP_INTERVAL_SECS),
    ));

    // Keep installed Agent SDKs aligned with the registry while every live
    // Agent is idle. Manual and automatic storage mutations share one lock.
    tokio::spawn(iyw_claw_lib::agent_auto_update_task(
        state.connection_manager.clone_ref(),
        iyw_claw_lib::db::AppDatabase {
            conn: state.db.conn.clone(),
        },
        state.emitter.clone(),
    ));

    tokio::spawn(iyw_claw_lib::commands::skill_market::auto_update_task(
        iyw_claw_lib::db::AppDatabase {
            conn: state.db.conn.clone(),
        },
    ));

    // Office watch preview servers: reap dead children + ref0 stragglers.
    if let Some(idle_timeout) = iyw_claw_lib::office_watch::idle_timeout_from_env() {
        tokio::spawn(iyw_claw_lib::office_watch::office_watch_idle_sweep_task(
            idle_timeout,
            std::time::Duration::from_secs(iyw_claw_lib::office_watch::SWEEP_INTERVAL_SECS),
        ));
    }

    // Automation engine (mirrors lib.rs setup): manual + scheduled fires,
    // event-bus completion, reconcile, boot recovery. One per process.
    if let Some(engine) = iyw_claw_lib::automation::build_engine(
        iyw_claw_lib::db::AppDatabase {
            conn: state.db.conn.clone(),
        },
        state.connection_manager.clone_ref(),
        state.emitter.clone(),
        state.acp_event_bus.clone(),
        state.data_dir.clone(),
    ) {
        tokio::spawn(iyw_claw_lib::automation::run_automation_engine(engine));
        tokio::spawn(iyw_claw_lib::commands::bot_groups::run_worker(
            state.db.conn.clone(),
            state.connection_manager.clone_ref(),
            (state.emitter.clone(), state.data_dir.clone()),
        ));
    }

    // Sweep abandoned upload staging files from any prior run before
    // serving the first request. The quota log/validate ran earlier in
    // `main` so strict-mode misconfigurations abort before we touch
    // disk; no second log line here.
    iyw_claw_lib::web::handlers::files::purge_upload_staging().await;

    // Build router
    let shutdown_signal = state.web_server_state.shutdown_signal();
    let router = iyw_claw_lib::web::router::build_router(
        state.clone(),
        token.clone(),
        iyw_claw_lib::web::static_assets::StaticAssetSource::directory(static_dir),
        Arc::clone(&shutdown_signal),
    );

    // Bind
    let addr = format!("{}:{}", host, port);
    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(listener) => listener,
        Err(e) => {
            tracing::error!("[SERVER] Failed to bind {}: {}", addr, e);
            let _ = shutdown_server_services(&state, builtin_mcp_service.as_ref()).await;
            return ExitCode::from(1);
        }
    };

    if let Err(e) = iyw_claw_lib::web::socket_inherit::mark_listener_non_inheritable(&listener) {
        tracing::warn!(
            "[SERVER][WARN] failed to mark listener non-inheritable: {}",
            e
        );
    }

    let local_addr = listener.local_addr().ok();
    let actual_port = local_addr.map(|a| a.port()).unwrap_or(port);
    // `IYW_CLAW_HOST` may be `localhost` or a bracketed IPv6 (`[::1]`); advertise
    // the concrete IP the socket bound to, not the raw config string.
    let advertised_host = advertise_host(local_addr, &host);

    // Publish runtime state so the settings page (served by us) shows
    // the truth — running on `actual_port` with this token — instead of
    // the placeholder "stopped" that triggers the stale-port banner.
    state.web_server_state.mark_externally_running(
        advertised_host.clone(),
        actual_port,
        token.clone(),
    );
    let addresses = addresses_for_bind(&advertised_host, actual_port);

    // Token on stderr ONLY (bearer credential — keep it out of the log files
    // and the in-app viewer); the bind addresses are safe to log normally.
    if desktop.is_none() {
        eprintln!("[SERVER] Token: {}", token);
    }
    tracing::info!("[SERVER] Listening on:");
    for addr in &addresses {
        tracing::info!("  {}", addr);
    }

    let desktop = desktop.map(|startup| startup.ready(&state, &router, (actual_port, token)));
    let is_desktop = desktop.is_some();
    let shutdown_mcp = builtin_mcp_service.clone();
    let shutdown = async move {
        let result = match desktop {
            Some(closed) => {
                let _ = closed.await;
                Ok(())
            }
            None => server_shutdown_signal().await,
        };
        if let Some(service) = shutdown_mcp.as_ref() {
            service.quiesce();
        }
        shutdown_signal.trigger();
        result
    };
    let serve_result = serve_until_shutdown(listener, router, shutdown).await;
    if let Err(e) = &serve_result {
        tracing::error!("[SERVER] Server error: {}", e);
    }
    if let Some(browser) = browser {
        if let Err(error) = browser.shutdown().await {
            tracing::warn!(code=?error.code, "GPUI browser shutdown incomplete");
        }
    }
    let services_completed = shutdown_server_services(&state, builtin_mcp_service.as_ref()).await;
    if is_desktop {
        state.terminal_manager.kill_all();
    }
    if serve_result.is_ok() && services_completed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

const SERVER_DRAIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);
const SERVER_SERVICE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(6);
const SERVER_CONNECTION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
const FORCED_SERVER_SERVICE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(6);
const FORCED_SERVER_CONNECTION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(12);

async fn serve_until_shutdown<F>(
    listener: tokio::net::TcpListener,
    router: axum::Router,
    shutdown_signal: F,
) -> Result<(), String>
where
    F: std::future::Future<Output = Result<(), String>> + Send + 'static,
{
    let (shutdown_started_tx, mut shutdown_started_rx) = tokio::sync::oneshot::channel();
    let signal_failure = Arc::new(std::sync::Mutex::new(None::<String>));
    let shutdown_failure = Arc::clone(&signal_failure);
    let shutdown = async move {
        let result = shutdown_signal.await;
        if let Err(error) = result {
            *shutdown_failure
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(error);
        }
        let _ = shutdown_started_tx.send(());
    };
    let mut server = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(shutdown)
            .await
    });
    let result = tokio::select! {
        result = &mut server => flatten_server_result(result),
        started = &mut shutdown_started_rx => {
            if started.is_err() {
                flatten_server_result(server.await)
            } else {
                drain_server_task(&mut server).await
            }
        }
    };
    let signal_error = signal_failure
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    match signal_error {
        Some(error) => Err(error),
        None => result,
    }
}

async fn drain_server_task(
    server: &mut tokio::task::JoinHandle<Result<(), std::io::Error>>,
) -> Result<(), String> {
    match tokio::time::timeout(SERVER_DRAIN_TIMEOUT, &mut *server).await {
        Ok(result) => flatten_server_result(result),
        Err(_) => {
            tracing::warn!(
                timeout_ms = SERVER_DRAIN_TIMEOUT.as_millis(),
                "[SERVER] graceful drain timed out; aborting HTTP server"
            );
            server.abort();
            let _ = server.await;
            Ok(())
        }
    }
}

fn flatten_server_result(
    result: Result<Result<(), std::io::Error>, tokio::task::JoinError>,
) -> Result<(), String> {
    match result {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(error.to_string()),
        Err(error) => Err(format!("server task failed: {error}")),
    }
}

async fn shutdown_server_services(
    state: &Arc<AppState>,
    builtin_mcp: Option<&Arc<iyw_claw_lib::acp::builtin_mcp::BuiltinMcpService>>,
) -> bool {
    state.web_server_state.shutdown_signal().trigger();
    if shutdown_server_services_inner(state, builtin_mcp).await {
        tracing::error!("[SERVER] MCP or Agent cleanup exceeded its stage budget; forcing a retry");
        return force_shutdown_server_services(state, builtin_mcp).await;
    }
    true
}

async fn shutdown_server_builtin_mcp(
    service: Option<&Arc<iyw_claw_lib::acp::builtin_mcp::BuiltinMcpService>>,
    timeout: std::time::Duration,
) -> bool {
    match service {
        Some(service) => tokio::time::timeout(timeout, service.shutdown())
            .await
            .unwrap_or(false),
        None => true,
    }
}

async fn shutdown_server_plugin_runtime(
    state: &Arc<AppState>,
    timeout: std::time::Duration,
) -> bool {
    tokio::time::timeout(timeout, state.plugin_supervisor.shutdown())
        .await
        .is_ok()
}

async fn disconnect_server_connections(
    state: &Arc<AppState>,
    timeout: std::time::Duration,
) -> (usize, bool) {
    match tokio::time::timeout(timeout, state.connection_manager.disconnect_all_checked()).await {
        Ok(report) => (report.disconnected, report.completed),
        Err(_) => (0, false),
    }
}

async fn disconnect_server_connections_with_retry(state: &Arc<AppState>) -> (usize, bool) {
    let (mut disconnected, mut completed) =
        disconnect_server_connections(state, SERVER_CONNECTION_TIMEOUT).await;
    if !completed {
        tracing::warn!("[SERVER] Agent cleanup timed out; retrying before MCP service reap");
        let (retry_disconnected, retry_completed) =
            disconnect_server_connections(state, FORCED_SERVER_CONNECTION_TIMEOUT).await;
        disconnected = disconnected.max(retry_disconnected);
        completed |= retry_completed;
    }
    (disconnected, completed)
}

async fn force_shutdown_server_services(
    state: &Arc<AppState>,
    builtin_mcp: Option<&Arc<iyw_claw_lib::acp::builtin_mcp::BuiltinMcpService>>,
) -> bool {
    if let Some(service) = builtin_mcp {
        service.quiesce();
    }
    let (disconnected, connection_completed) =
        disconnect_server_connections(state, FORCED_SERVER_CONNECTION_TIMEOUT).await;
    let builtin_result =
        shutdown_server_builtin_mcp(builtin_mcp, FORCED_SERVER_SERVICE_TIMEOUT).await;
    let plugin_runtime_completed =
        shutdown_server_plugin_runtime(state, FORCED_SERVER_SERVICE_TIMEOUT).await;
    tracing::error!(
        forced_service_timeout_ms = FORCED_SERVER_SERVICE_TIMEOUT.as_millis(),
        forced_connection_timeout_ms = FORCED_SERVER_CONNECTION_TIMEOUT.as_millis(),
        builtin_mcp_completed = builtin_result,
        plugin_runtime_completed,
        disconnected,
        connection_completed,
        "[SERVER] forced MCP entrypoint cleanup completed"
    );
    builtin_result && plugin_runtime_completed && connection_completed
}

async fn shutdown_server_services_inner(
    state: &Arc<AppState>,
    builtin_mcp: Option<&Arc<iyw_claw_lib::acp::builtin_mcp::BuiltinMcpService>>,
) -> bool {
    iyw_claw_lib::computer::bootstrap::shutdown().await;
    if let Some(service) = builtin_mcp {
        service.quiesce();
    }
    iyw_claw_lib::office_watch::stop_all_office_watches();
    let (disconnected, connection_completed) =
        disconnect_server_connections_with_retry(state).await;
    let mut builtin_mcp_completed =
        shutdown_server_builtin_mcp(builtin_mcp, SERVER_SERVICE_TIMEOUT).await;
    let mut plugin_runtime_completed =
        shutdown_server_plugin_runtime(state, SERVER_SERVICE_TIMEOUT).await;
    if !builtin_mcp_completed {
        tracing::warn!(
            builtin_mcp_completed,
            "[SERVER] MCP entrypoint cleanup timed out; retrying service reap"
        );
        builtin_mcp_completed |=
            shutdown_server_builtin_mcp(builtin_mcp, FORCED_SERVER_SERVICE_TIMEOUT).await;
    }
    if !plugin_runtime_completed {
        plugin_runtime_completed |=
            shutdown_server_plugin_runtime(state, FORCED_SERVER_SERVICE_TIMEOUT).await;
    }
    tracing::info!(
        disconnected,
        builtin_mcp_completed,
        plugin_runtime_completed,
        connection_completed,
        builtin_mcp = builtin_mcp.is_some(),
        "[SERVER] process services stopped"
    );
    !(builtin_mcp_completed && plugin_runtime_completed && connection_completed)
}

#[cfg(unix)]
async fn server_shutdown_signal() -> Result<(), String> {
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|error| format!("SIGTERM handler: {error}"))?;
    tokio::select! {
        result = tokio::signal::ctrl_c() => {
            result.map_err(|error| format!("Ctrl+C handler: {error}"))
        },
        _ = terminate.recv() => Ok(()),
    }
}

#[cfg(not(unix))]
async fn server_shutdown_signal() -> Result<(), String> {
    tokio::signal::ctrl_c()
        .await
        .map_err(|error| format!("Ctrl+C handler: {error}"))
}

fn default_data_dir() -> PathBuf {
    dirs::data_dir()
        .map(|d| d.join("iyw-claw"))
        .unwrap_or_else(|| PathBuf::from(".iyw-claw-data"))
}
