// ACP 的类型化处理器链在 release 布局计算中超过默认 128 层，按编译器诊断设定上限。
#![recursion_limit = "256"]

pub mod acp;
pub use acp::{
    agent_auto_update_task, idle_sweep_task, idle_timeout_from_env, lifecycle_subscriber_task,
    max_idle_connections_from_env, prompt_stall_timeout_from_env, SWEEP_INTERVAL_SECS,
};
pub use network::proxy::init_proxy_from_db;
mod app_error;
pub mod app_state;
pub mod brand;
pub mod automation;
pub mod browser;
pub mod chat_channel;
pub mod commands;
pub mod computer;
mod context_governor;
pub mod db;
pub mod desktop_bootstrap;
#[cfg(all(feature = "tauri-runtime", target_os = "windows"))]
mod desktop_runtime;
#[cfg(feature = "tauri-runtime")]
mod desktop_shutdown;
#[cfg(all(target_os = "windows", not(debug_assertions)))]
mod desktop_startup_gate;
pub mod display_assets;
#[path = "../distribution-platform.rs"]
mod distribution_platform;
#[path = "../system-compatibility.rs"]
mod system_compatibility;
pub mod git_credential;
pub mod git_repo;
pub mod github_mirror;
pub mod internal_xinghe_worker;
pub mod keyring_store;
pub mod logging;
pub mod managed_environment;
pub mod models;
#[cfg(feature = "tauri-runtime")]
pub mod native_page;
mod network;
pub mod office_watch;
pub mod office_embedded;
pub mod parsers;
pub mod paths;
pub mod plugin_runtime;
#[cfg(feature = "tauri-runtime")]
pub mod preferences;
pub mod preview_resources;
pub mod process;
pub mod remote_image;
#[cfg(not(feature = "tauri-runtime"))]
mod server_channel_target_crypto;
#[cfg(not(feature = "tauri-runtime"))]
mod server_secret_store;
pub mod shared_runtime;
#[cfg(feature = "tauri-runtime")]
mod share_deep_link;
#[cfg(feature = "tauri-runtime")]
mod native_share;
pub mod supervise;
pub mod system_skills;
mod terminal;
pub mod update;
pub mod user_memory;
pub mod web;
#[cfg(feature = "tauri-runtime")]
mod webview_memory;
#[cfg(feature = "tauri-runtime")]
mod webview_permissions;
#[cfg(all(feature = "tauri-runtime", target_os = "windows"))]
mod webview_recovery;
pub mod wecom_ai;
#[cfg(target_os = "windows")]
mod windows_file_clipboard;
pub mod workspace_state;
pub mod workspace_transfer;

/// Sweep stale ACP binary cache trash created by the rename-aside fallback in
/// `acp::binary_cache::clear_agent_cache`. Safe to call any time; intended to
/// be invoked once at startup from a detached OS thread. Does not block, does
/// not panic, errors are silently dropped.
pub fn sweep_acp_binary_trash() {
    if let Some(paths) = crate::acp::agent_storage::AgentStoragePaths::active() {
        crate::acp::binary_cache::sweep_trash(&paths);
        crate::acp::npm_runtime::sweep_trash(&paths);
    }
}

#[cfg(feature = "tauri-runtime")]
mod tauri_app {
    use crate::acp::manager::ConnectionManager;
    use crate::chat_channel::manager::ChatChannelManager;
    use crate::commands::{
        acp as acp_commands, agent_concurrency as agent_concurrency_commands,
        agent_input as agent_input_commands, agent_storage as agent_storage_commands,
        announcement as announcement_commands,
        agent_version_center_tauri, app_update as app_update_commands,
        automation as automation_commands, automation_draft as automation_draft_commands, backup,
        browser as browser_commands, capability_policy_tauri,
        chat_attachments as chat_attachment_commands, chat_channel as chat_channel_commands,
        chat_image as chat_image_commands, conversations, delegation as delegation_commands,
        desktop as desktop_commands, display_assets as display_asset_commands,
        experts as experts_commands, feedback as feedback_commands, file_io, folder_commands,
        folders, idle_agent_settings, internet_tools as internet_tools_commands,
        iyw_account as iyw_account_commands, logging as logging_commands,
        managed_skills as managed_skills_commands, mcp as mcp_commands,
        model_provider as model_provider_commands, notification,
        office_tools as office_tools_commands, performance as performance_commands,
        plugin_apps as plugin_apps_commands, question as question_commands,
        quick_messages as quick_messages_commands, realtime_voice as realtime_voice_commands,
        remote_chat_image_upload as remote_chat_image_upload_commands,
        remote_image as remote_image_commands, remote_proxy as remote_proxy_commands,
        remote_workspace as remote_workspace_commands,
        runtime_bootstrap as runtime_bootstrap_commands, scenarios as scenarios_commands,
        scenario_cases as scenario_case_commands,
        session_config as session_config_commands, session_info as session_info_commands,
        skill_inventory as skill_inventory_commands, skill_market as skill_market_commands,
        system_settings, system_skills as system_skills_commands,
        task_artifacts as task_artifact_commands, terminal as terminal_commands,
        usage as usage_commands, user_memory as user_memory_commands, version_control, windows,
        workspace_state as workspace_state_commands,
    };
    use crate::terminal::manager::TerminalManager;
    use crate::{db, git_credential, network, paths, process, web};
    use tauri::{Emitter, Manager};

    const INSTALLER_RESTORE_ARG: &str = "--restore-installer-session";

    fn installer_restore_requested() -> bool {
        std::env::args_os().any(|arg| arg == std::ffi::OsStr::new(INSTALLER_RESTORE_ARG))
    }

    fn main_window_entry_url(restore_installer_session: bool) -> tauri::WebviewUrl {
        let path = if restore_installer_session {
            "?restore=installer"
        } else {
            "index.html"
        };
        tauri::WebviewUrl::App(path.into())
    }

    #[cfg(target_os = "windows")]
    fn set_app_user_model_id() {
        let app_id = crate::brand::identifier()
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>();
        // SAFETY: app_id is NUL-terminated and remains alive for this call.
        let result = unsafe {
            windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(app_id.as_ptr())
        };
        if result < 0 {
            tracing::warn!(
                target: "iyw_claw_startup",
                identifier = crate::brand::identifier(),
                hresult = result,
                "failed to set Windows AppUserModelID"
            );
        }
    }

    fn summarize_web_auto_start_error(err: &crate::app_error::AppCommandError) -> String {
        match err
            .detail
            .as_deref()
            .filter(|detail| !detail.trim().is_empty())
        {
            Some(detail) if detail != err.message.as_str() => {
                format!("{}: {}", err.message, detail)
            }
            _ => err.message.clone(),
        }
    }

    fn notify_web_auto_start_failed(
        app: &tauri::AppHandle,
        port: u16,
        err: &crate::app_error::AppCommandError,
    ) {
        let app = app.clone();
        let body = format!(
            "Could not start the Web service on port {}: {}",
            port,
            summarize_web_auto_start_error(err)
        );
        tauri::async_runtime::spawn(async move {
            let _ = notification::send_notification(app, "iyw-claw Web service".to_string(), body)
                .await;
        });
    }

    /// On Windows, opt-out users can disable WebView2 hardware acceleration to
    /// work around AMD/Intel GPU driver bugs that produce a black-screen
    /// webview. The flag is stored in a tiny sidecar file at
    /// `~/.iyw-claw/preferences.json` so it can be read **before** the Tauri
    /// builder, plugins, or tokio runtime start — once a tokio worker is alive,
    /// `std::env::set_var` would race with concurrent `getenv` calls from
    /// libraries like reqwest/rustls that read `HTTP_PROXY` etc.
    #[cfg(target_os = "windows")]
    fn apply_webview2_rendering_override() {
        // Matches the dominant pattern across the Tauri 2 ecosystem (Dorion,
        // Seelen-UI, and most production Tauri 2 apps that ship a "disable
        // hardware acceleration" toggle all use `--disable-gpu`).
        const DISABLE_GPU_ARGS: [&str; 1] = ["--disable-gpu"];
        const ENV_KEY: &str = "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS";

        let prefs = crate::preferences::load();
        if !prefs.disable_hardware_acceleration {
            return;
        }

        let mut tokens: Vec<String> = match std::env::var(ENV_KEY) {
            Ok(prev) => prev.split_whitespace().map(str::to_string).collect(),
            Err(_) => Vec::new(),
        };
        for arg in DISABLE_GPU_ARGS {
            if !tokens.iter().any(|t| t == arg) {
                tokens.push(arg.to_string());
            }
        }
        // SAFETY: called before any tokio worker or plugin thread spawns, so
        // no concurrent `getenv` can race. `set_var` is `unsafe` since Rust 1.82.
        unsafe {
            std::env::set_var(ENV_KEY, tokens.join(" "));
        }
    }

    #[cfg_attr(mobile, tauri::mobile_entry_point)]
    pub fn run() {
        if let Err(error) = crate::brand::initialize() {
            crate::logging::emergency::write_event("brand_configuration", "error", "startup", Some(error));
            return;
        }
        crate::logging::emergency::install_panic_hook();

        // Resolve the installed product root before logging so the first
        // startup diagnostics land beside app/runtime/config/data.
        let environment_stage =
            crate::logging::emergency::StartupStage::new("pre-runtime-environment");
        let desktop_bootstrap = crate::desktop_bootstrap::apply_pre_runtime_environment();
        environment_stage.complete();

        // Install the logging subscriber first so it captures everything from
        // here on. The file appender's logs dir is resolved from env (no DB
        // needed); hold the guard for the whole process so buffered file lines
        // flush on a graceful exit.
        let logging_stage = crate::logging::emergency::StartupStage::new("logging-init");
        let _log_guard = crate::logging::init::init_desktop();
        logging_stage.complete();

        #[cfg(target_os = "windows")]
        set_app_user_model_id();

        tracing::info!(
            target: "iyw_claw_startup",
            event = "process_context",
            app_version = env!("CARGO_PKG_VERSION"),
            brand_id = crate::brand::id(),
            app_identifier = crate::brand::identifier(),
            pid = std::process::id(),
            os = std::env::consts::OS,
            arch = std::env::consts::ARCH,
            log_dir = %crate::paths::iyw_claw_logs_root().display(),
            emergency_log = ?crate::logging::emergency::emergency_path(),
            "desktop process diagnostics initialized"
        );

        #[cfg(all(target_os = "windows", not(debug_assertions)))]
        let startup_gate = match crate::desktop_startup_gate::acquire() {
            Ok(gate) => gate,
            Err(error) => {
                tracing::error!(
                    target: "iyw_claw_startup",
                    event = "startup_gate_failed",
                    error = %error,
                    "desktop launch stopped before Tauri initialization"
                );
                return;
            }
        };

        // Apply the WebView2 rendering override before *any* tokio worker
        // exists or any plugin reads the env. See doc comment above.
        #[cfg(target_os = "windows")]
        {
            let stage = crate::logging::emergency::StartupStage::new("webview-rendering-override");
            apply_webview2_rendering_override();
            stage.complete();
        }

        let path_stage = crate::logging::emergency::StartupStage::new("path-environment");
        match fix_path_env::fix() {
            Ok(()) => path_stage.complete(),
            Err(err) => {
                tracing::error!(error = %err, "[PATH] fix_path_env failed");
                path_stage.fail(&err);
            }
        }
        let tools_stage = crate::logging::emergency::StartupStage::new("managed-tools-path");
        process::ensure_managed_tools_in_path();
        tools_stage.complete();

        let restore_installer_session = installer_restore_requested();
        tracing::info!(
            target: "iyw_claw_startup",
            restore_installer_session,
            "resolved desktop entry route"
        );

        #[cfg(target_os = "windows")]
        crate::logging::emergency::run_stage("async-runtime", || {
            crate::desktop_runtime::install();
            Ok::<(), std::io::Error>(())
        }).expect("Desktop async runtime initialization failed");

        let builder = tauri::Builder::default();

        // Must be the first plugin: it short-circuits second launches by
        // signalling the running instance and exiting before any other
        // initialization. The callback runs in the *original* process.
        //
        // Skipped in debug builds so a locally-built `cargo run` instance
        // can run alongside an installed release build of iyw-claw during
        // development. Debug desktop builds use an isolated SQLite file, but
        // they still share other `app.iywclaw` data-dir artifacts with release.
        #[cfg(not(debug_assertions))]
        let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            let from_autostart = desktop_commands::args_request_autostart(args);
            tracing::info!(
                target: "iyw_claw_startup",
                main_window_present = app.get_webview_window("main").is_some(),
                from_autostart,
                "second desktop launch forwarded to running instance"
            );
            if !from_autostart {
                windows::show_main_window(app);
            }
        }));

        let builder = builder.plugin(crate::brand::plugin());
        #[cfg(target_os = "windows")]
        let builder = builder.plugin(crate::webview_recovery::plugin());
        let builder = builder.plugin(tauri_plugin_deep_link::init());
        let builder = builder.plugin(tauri_plugin_global_shortcut::Builder::new().build());
        let autostart = tauri_plugin_autostart::Builder::new().arg("--from-autostart");
        let autostart = if crate::brand::id() == "iyw" { autostart }
            else { autostart.app_name(crate::brand::credential_service()) };
        let builder = builder.plugin(autostart.build());

        let build_stage = crate::logging::emergency::StartupStage::new("tauri-build");
        let builder = builder
            // Persist every window flag EXCEPT decorations and visibility.
            // Decorations are a
            // per-platform decision made by `apply_platform_window_style`
            // (undecorated on Windows/Linux so the app draws its own chrome),
            // not a user preference. Restoring a stale `decorated: true` saved
            // by an older build would call `set_decorations(true)` after the
            // window is built and re-add the native title bar on top of the
            // app's own toolbar — the Linux "double title bar". Visibility is
            // launch intent, so restoring it must not override an autostart
            // launch that deliberately creates the main window hidden.
            .plugin(
                tauri_plugin_window_state::Builder::new()
                    .with_filter(|label| !label.starts_with("browser-"))
                    .with_state_flags(
                        tauri_plugin_window_state::StateFlags::all()
                            & !tauri_plugin_window_state::StateFlags::DECORATIONS
                            & !tauri_plugin_window_state::StateFlags::VISIBLE,
                    )
                    .build(),
            )
            .plugin(tauri_plugin_opener::init())
            .plugin(tauri_plugin_dialog::init())
            .plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(tauri_plugin_process::init());
        // Win7 没有 WinRT toast；普通平台保持原有插件注册顺序。
        #[cfg(not(all(windows, target_vendor = "win7")))]
        let builder = builder.plugin(tauri_plugin_notification::init());
        let app = builder
            .manage(ConnectionManager::new())
            .manage(TerminalManager::new())
            .manage(ChatChannelManager::new())
            .manage(realtime_voice_commands::RealtimeVoiceState::default())
            .manage(crate::webview_memory::MainWebviewMemoryController::default())
            .manage(windows::SettingsWindowState::new())
            .manage(windows::conversation_window::ConversationWindowState::default())
            .manage(windows::plugin_window::PluginWindowState::default())
            .manage(windows::CommitWindowState::new())
            .manage(windows::MergeWindowState::new())
            .manage(web::WebServerState::new())
            // Remote-workspace IPC proxy. Routes HTTP / WS for windows
            // opened against a remote iyw-claw-server through Rust so we
            // bypass webview mixed-content blocking and can centrally
            // manage per-window subscriptions.
            .manage(std::sync::Arc::new(
                crate::commands::remote_proxy::RemoteProxyState::new(),
            ))
            .manage(
                remote_chat_image_upload_commands::RemoteChatImageUploadState::default(),
            )
            .manage(std::sync::Arc::new(
                crate::workspace_transfer::WorkspaceTransferManager::new_from_env(),
            ))
            .manage(std::sync::Arc::new(
                web::event_bridge::WebEventBroadcaster::new(),
            ))
            // In-process ACP event bus — typed `Arc<EventEnvelope>` delivery
            // to lifecycle / chat-channel subscribers. Distinct from
            // the JSON-shape `WebEventBroadcaster` above. The metrics handle
            // lives inside the bus so the `/debug/event_metrics` endpoint
            // and shutdown logs can read it.
            .manage({
                let metrics =
                    std::sync::Arc::new(crate::acp::EventBusMetrics::default());
                std::sync::Arc::new(crate::acp::InternalEventBus::new(metrics))
            })
            // Source of truth for an in-flight app self-update. Shared with the
            // embedded web server's AppState so HTTP and webview clients see the
            // same download progress; lets the upgrade UI survive navigation.
            .manage(crate::update::new_update_state_handle())
            .setup(move |app| {
                crate::share_deep_link::setup(app.handle())?;
                crate::native_share::setup(app.handle());
                let setup_stage = crate::logging::emergency::StartupStage::new("tauri-setup");
                let app_data_dir =
                    crate::logging::emergency::run_stage("resolve-app-data-dir", || {
                        app.path().app_data_dir()
                    })?;

                // Unify the data root across every consumer:
                //   * SQLite database (initialised below)
                //   * `paths::iyw_claw_uploads_root`
                //   * `AppState.data_dir` and every desktop command
                //     that injects a git credential helper / askpass
                //     into a subprocess (terminal, ACP, folder ops)
                //
                // The contract is "one effective root, end of story."
                // `paths::resolve_effective_data_dir` is the single
                // source of truth; every desktop call site that
                // historically read `app.path().app_data_dir()` and
                // passed it to a credential helper has been migrated
                // to the same helper so a pre-set `IYW_CLAW_DATA_DIR` is
                // honored end-to-end.
                //
                // We also write the absolutized value back to the env,
                // even when the operator pre-set it, so:
                //   * subprocesses inherit an absolute path (a relative
                //     `IYW_CLAW_DATA_DIR` would otherwise re-resolve
                //     against the subprocess CWD, which may differ
                //     from ours), and
                //   * any future caller that reaches for the env
                //     directly sees the same value the in-process
                //     resolver returns.
                //
                // `set_var` is `unsafe` in edition 2024. We are still
                // single-threaded at this point: `setup` runs on the
                // main thread before any window or async runtime task
                // reads the var, the Tauri plugins registered above
                // (window state, opener, dialog, updater, process,
                // notification) do not read `IYW_CLAW_DATA_DIR`, and the
                // value is never mutated again for the lifetime of the
                // process.
                let effective_data_dir = paths::resolve_effective_data_dir(&app_data_dir);
                remote_chat_image_upload_commands::cleanup_stale_uploads(&effective_data_dir);
                // SAFETY: see the rationale block above — still
                // single-threaded at setup; edition 2024 will require
                // the `unsafe` block, mirroring the WebView2 rendering
                // override.
                unsafe {
                    std::env::set_var("IYW_CLAW_DATA_DIR", &effective_data_dir);
                }
                app.manage(
                    crate::browser::BrowserSessionManager::new_desktop(
                        paths::iyw_claw_user_dir(),
                        app.state::<ConnectionManager>().clone_ref(),
                    )
                    .with_app_handle(app.handle().clone()),
                );

                // IR-006：更新后的首次启动对比持久区摘要（一次性记录）。
                // 更新只替换 `app`，不触碰受管组件/用户数据；摘要变化意味着
                // 升级保护被破坏，需要远端 E2E 断言与告警。
                {
                    let digest_data_dir = effective_data_dir.clone();
                    tauri::async_runtime::block_on(async move {
                        match crate::update::digest::verify_after_update(&digest_data_dir).await {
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
                    });
                }

                // `IYW_CLAW_HOME` overrides `IYW_CLAW_DATA_DIR` inside
                // `paths::iyw_claw_uploads_root` for
                // backwards-compatibility with the legacy `~/.iyw-claw/`
                // layout. If both are set and point at different roots,
                // uploads land on `IYW_CLAW_HOME` while the database
                // lands on `IYW_CLAW_DATA_DIR` — a silent split. The
                // backup story here is "loud warning, no automatic
                // override": the operator likely meant one of them, but
                // we don't know which.
                if let Some(home) = std::env::var_os("IYW_CLAW_HOME").filter(|s| !s.is_empty()) {
                    let home_path = git_credential::absolutize(std::path::Path::new(&home));
                    if home_path != effective_data_dir {
                        tracing::warn!(
                            "[paths][WARN] IYW_CLAW_HOME ({}) and IYW_CLAW_DATA_DIR ({}) point at different roots. \
                             Uploads follow IYW_CLAW_HOME; the database follows IYW_CLAW_DATA_DIR. \
                             Unset one or align them to avoid split state.",
                            home_path.display(),
                            effective_data_dir.display()
                        );
                    }
                }

                let app_version = env!("CARGO_PKG_VERSION");
                let user_memory_resolution = desktop_bootstrap.user_memory_root().clone();
                let user_memory_restore_root = user_memory_resolution
                    .as_ref()
                    .ok()
                    .map(|resolved| resolved.path.as_path());
                let database_initialization =
                    crate::logging::emergency::run_stage("database-initialize", || {
                        tauri::async_runtime::block_on(
                            db::init_database_with_restore_state(
                                &effective_data_dir,
                                app_version,
                                user_memory_restore_root,
                            ),
                        )
                    })
                    .map_err(|e| e.to_string())?;
                let database = database_initialization.database;
                let restore_memory = database_initialization.restore_memory;

                // Eagerly generate and persist installation_id on first launch
                // so every subsequent network call has a non-empty
                // X-IYW-Installation-ID header. This is a no-op after the first run.
                if let Err(error) = tauri::async_runtime::block_on(
                    crate::update::preferences::load(&database.conn),
                ) {
                    tracing::warn!("[startup] failed to initialize update preferences: {error}");
                }

                let initial_agent_root =
                    crate::desktop_bootstrap::initial_agent_storage_root(
                        desktop_bootstrap.selected_root(),
                        &effective_data_dir,
                    );
                crate::logging::emergency::run_stage("agent-storage-initialize", || {
                    tauri::async_runtime::block_on(
                        crate::desktop_bootstrap::ensure_initial_agent_storage(
                            &database.conn,
                            &initial_agent_root,
                        ),
                    )
                })
                .map_err(|error| error.to_string())?;

                if let Some(previous_root) = tauri::async_runtime::block_on(
                    crate::desktop_bootstrap::reconcile_agent_storage_root(
                        &database.conn,
                        &initial_agent_root,
                    ),
                )
                .map_err(|error| error.to_string())?
                {
                    tracing::warn!(
                        previous_root = %previous_root.display(),
                        new_root = %initial_agent_root.display(),
                        "[agent-storage] initialized persisted root from the desktop layout"
                    );
                }

                match tauri::async_runtime::block_on(crate::acp::agent_storage::load_config(
                    &database.conn,
                )) {
                    Ok(persisted) => {
                        if let Some((paths, config)) =
                            crate::acp::agent_storage::effective_startup_config(
                                std::env::var_os(
                                    crate::acp::agent_storage::STORAGE_ROOT_ENV,
                                ),
                                persisted.as_ref(),
                                None,
                            )
                        {
                            tauri::async_runtime::block_on(crate::acp::agent_storage::migrate_legacy_codex_profile(
                                &paths,
                                &config,
                                Some(&database.conn),
                            ))
                            .map_err(|error| {
                                format!("failed to migrate Xinghe profile directory: {error}")
                            })?;
                            crate::acp::agent_storage::activate_startup_profile_env(
                                &paths,
                                &config,
                            );
                            if let Err(error) =
                                crate::acp::provider_overlay::enforce_existing_active_provider_overlays()
                            {
                                tracing::error!(
                                    "[agent-storage] failed to repair private provider configuration: {error}"
                                );
                            }
                            tracing::info!(
                                "[agent-storage] activated private root {}",
                                paths.root().display()
                            );
                        }
                    }
                    Err(error) => {
                        tracing::error!(
                            "[agent-storage] failed to load persisted settings: {error}"
                        );
                    }
                }
                app.manage(database);
                crate::plugin_runtime::global::install_database(
                    app.state::<db::AppDatabase>().conn.clone(),
                );
                let plugin_registry = tauri::async_runtime::block_on(
                    crate::plugin_runtime::registry::PluginRegistry::load(
                        &app.state::<db::AppDatabase>().conn,
                    ),
                )
                .unwrap_or_else(|error| {
                    tracing::error!(error = %error, "[plugin-registry] startup restore failed closed");
                    crate::plugin_runtime::registry::PluginRegistry::default()
                });
                let plugin_registry =
                    crate::plugin_runtime::registry::install_global(plugin_registry);
                let plugin_supervisor =
                    crate::plugin_runtime::global::install_supervisor(std::sync::Arc::new(
                        crate::plugin_runtime::supervisor::PluginRuntimeSupervisor::new(),
                    ));
                let plugin_router = crate::plugin_runtime::router::PluginRouter::new(
                    plugin_registry.clone(),
                    plugin_supervisor.clone(),
                );
                let plugin_router = crate::plugin_runtime::global::install_router(plugin_router);
                let plugin_apps = crate::plugin_runtime::global::install_apps(
                    crate::plugin_runtime::app_host::PluginAppRegistry::default(),
                );
                app.manage(plugin_registry);
                app.manage(plugin_supervisor);
                app.manage(plugin_router);
                app.manage(plugin_apps);
                let catalog = tauri::async_runtime::block_on(
                    crate::acp::version_center::CatalogStore::load(
                        &app.state::<db::AppDatabase>().conn,
                    ),
                );
                app.manage(catalog);
                let (capability_policy, capability_policy_refresh) =
                    tauri::async_runtime::block_on(
                        crate::app_state::build_capability_policy_stack(
                            app.state::<db::AppDatabase>().conn.clone(),
                        ),
                    );
                app.manage(capability_policy);
                app.manage(capability_policy_refresh);
                {
                    let catalog = app
                        .state::<crate::acp::version_center::CatalogStore>()
                        .inner()
                        .clone();
                    let conn = app.state::<db::AppDatabase>().conn.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(error) = catalog.refresh(&conn).await {
                            tracing::info!(error = %error, "[agent-version-center] startup refresh deferred");
                        }
                    });
                }
                let user_memory = std::sync::Arc::new(
                    crate::user_memory::UserMemoryService::from_resolution(
                        app.state::<db::AppDatabase>().conn.clone(),
                        user_memory_resolution,
                    ).with_managed_chat_root(&effective_data_dir),
                );
                let startup_harvest = user_memory.clone();
                tauri::async_runtime::spawn(async move {
                    startup_harvest.start_background_workers();
                });
                let startup_memory_refresh = user_memory.clone();
                tauri::async_runtime::spawn(async move {
                    startup_memory_refresh.schedule_index_refresh();
                });
                restore_memory.schedule_index_refresh(|| {
                    let user_memory_refresh = user_memory.clone();
                    tauri::async_runtime::spawn(async move {
                        user_memory_refresh.schedule_index_refresh();
                    });
                });
                app.state::<ConnectionManager>()
                    .install_user_memory(user_memory.clone());
                app.state::<ConnectionManager>()
                    .install_version_center(
                        app.state::<db::AppDatabase>().conn.clone(),
                        effective_data_dir.clone(),
                    );
                app.state::<ConnectionManager>().install_capability_policy(
                    app.state::<crate::acp::capability_policy::CapabilityPolicyStore>()
                        .inner()
                        .clone(),
                );
                app.manage(user_memory.clone());

                // Restore and apply saved system proxy settings before any network operation.
                let db = app.state::<db::AppDatabase>();
                tauri::async_runtime::block_on(network::proxy::init_proxy_from_db(&db.conn));
                let pending_activation_started = std::time::Instant::now();
                match tauri::async_runtime::block_on(
                    crate::acp::version_center::consume_pending_activations_at_startup(
                        &db.conn,
                        &effective_data_dir,
                    ),
                ) {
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

                crate::update::scheduler::spawn(
                    app.handle().clone(),
                    db.conn.clone(),
                    app.state::<crate::update::AppUpdateStateHandle>()
                        .inner()
                        .clone(),
                );

                // 窗口创建前的同步准备此前没有阶段埋点，耗时波动无法归因。
                let tray_stage = crate::logging::emergency::StartupStage::new("appearance-and-tray");
                // Logging phase 2/3: override the default level from the
                // persisted `logging.level` now that the DB is open, then wire
                // the emitter so the Logs viewer's live tail (`logs://appended`)
                // starts flowing.
                tauri::async_runtime::block_on(crate::logging::init::apply_persisted_level(
                    &db.conn,
                ));
                if let Some(hub) = crate::logging::hub::log_hub() {
                    hub.set_emitter(crate::web::event_bridge::EventEmitter::Tauri(
                        app.handle().clone(),
                    ));
                }

                // Load saved appearance settings before any window is created.
                tauri::async_runtime::block_on(windows::load_saved_zoom(&db.conn));
                tauri::async_runtime::block_on(windows::load_saved_appearance_mode(&db.conn));

                // System tray: required for the WeChat-style hide-on-close
                // flow on Windows/Linux (no built-in dock to bring the
                // workspace back). Locale comes from the persisted language
                // settings; system mode falls back to English here, which
                // the user can fix by switching to manual mode.
                let tray_locale = tauri::async_runtime::block_on(
                    crate::commands::system_settings::load_system_language_settings(&db.conn),
                )
                .map(|settings| settings.language)
                .unwrap_or_default();
                let recent_tray_projects = tauri::async_runtime::block_on(
                    crate::db::service::folder_service::list_folders(&db.conn),
                )
                .unwrap_or_else(|error| {
                    tracing::warn!(error = %error, "[Tray] failed to load recent projects");
                    Vec::new()
                });
                if let Err(err) = windows::install_tray_icon(
                    app.handle(),
                    tray_locale,
                    &recent_tray_projects,
                ) {
                    tracing::error!("[Tray] failed to install tray icon: {err}");
                }
                tray_stage.complete();

                // Sweep stale ACP binary cache trash (rename-aside fallback
                // artifacts). Detached OS thread: cannot block startup, panics
                // are caught and dropped, errors are silenced, no subprocesses
                // spawned. Anything still locked is left for next startup.
                std::thread::spawn(|| {
                    let _ = std::panic::catch_unwind(|| {
                        crate::sweep_acp_binary_trash();
                    });
                });

                // Install bundled expert skills into the central store
                // (`~/.iyw-claw/skills/`). Runs in the background and does
                // not block startup; failures are logged but non-fatal.
                let managed_distribution_db = db.conn.clone();
                let system_skills_data_dir = effective_data_dir.clone();
                let system_skills_emitter =
                    crate::web::event_bridge::EventEmitter::Tauri(app.handle().clone());
                let (startup_maintenance_ready_tx, startup_maintenance_ready_rx) =
                    tokio::sync::oneshot::channel();
                tauri::async_runtime::spawn(async move {
                    let report = crate::commands::experts::ensure_central_experts_installed().await;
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
                    crate::commands::experts::cleanup_retired_skill_activation_policies(
                        &managed_distribution_db,
                        &report.retired,
                    )
                    .await;
                    crate::system_skills::startup_update_core(
                        &managed_distribution_db,
                        &system_skills_data_dir,
                        &system_skills_emitter,
                    )
                    .await;
                    if let Err(error) = crate::commands::acp::reconcile_shared_market_skills(
                        &managed_distribution_db,
                    )
                    .await
                    {
                        tracing::warn!(
                            "[skills] startup central skill reconcile failed: {error}"
                        );
                    }
                    crate::commands::skill_watch::spawn_central_skill_watcher(
                        managed_distribution_db.clone(),
                    );
                    if let Err(error) = crate::commands::managed_skills::reconcile_all_core(
                        &managed_distribution_db,
                    )
                    .await
                    {
                        tracing::warn!("[managed-skills] startup reconcile failed: {error}");
                    }
                    if let Err(error) =
                        crate::commands::managed_skills::reconcile_wecom_unified_core(
                            &managed_distribution_db,
                        )
                        .await
                    {
                        tracing::warn!(
                            "[managed-skills] startup conditional WeCom reconcile failed: {error}"
                        );
                    }
                    if let Err(error) = crate::commands::mcp_sync::reconcile_all_managed_mcp(
                        &managed_distribution_db,
                    )
                    .await
                    {
                        tracing::warn!("[managed-mcp] startup reconcile failed: {error}");
                    }
                    match crate::commands::internet_tools::bootstrap_core().await {
                        Ok(synced) => {
                            tracing::info!("[internet-tools] bootstrap ok: synced={synced}");
                            if let Err(error) = crate::commands::managed_skills::reconcile_persisted_family_core(
                                &managed_distribution_db,
                                crate::commands::managed_skills::ManagedSkillFamily::InternetTools,
                            )
                            .await
                            {
                                tracing::warn!("[internet-tools] managed skill reconcile failed: {error}");
                            }
                        }
                        Err(error) => {
                            tracing::warn!("[internet-tools] startup bootstrap failed: {error}");
                        }
                    }
                    let _ = startup_maintenance_ready_tx.send(());
                    crate::commands::skill_market::spawn_background_availability_reconcile(
                        managed_distribution_db.clone(),
                    );
                });

                // Reclaim orphaned chat scratch dirs (pre-send drafts that never
                // bound to a conversation, plus dirs left behind by deleted chat
                // conversations). Background, non-blocking; failures are logged
                // but non-fatal — anything still in use is left for next startup.
                {
                    let gc_conn = app.state::<db::AppDatabase>().conn.clone();
                    let gc_data_dir = effective_data_dir.clone();
                    tauri::async_runtime::spawn(async move {
                        match crate::commands::conversations::gc_orphan_chat_dirs_core(
                            &gc_conn,
                            &gc_data_dir,
                        )
                        .await
                        {
                            Ok(n) if n > 0 => tracing::info!(
                                "[conversations] chat-dir GC: reclaimed {n} orphan scratch dir(s)"
                            ),
                            Ok(_) => {}
                            Err(err) => {
                                tracing::error!("[conversations] chat-dir GC failed: {err}")
                            }
                        }
                    });
                }

                // Delegation broker + MCP business listener. Built from the managed
                // ConnectionManager + DB so spawn / depth-lookup work against
                // live state. Managed alongside the existing per-resource
                // states so commands (Tauri + web) can resolve them by type.
                // MUST run before the LifecycleSubscriber spawn below so the
                // broker handle is available to it.
                let computer_stage = crate::logging::emergency::StartupStage::new("computer-runtime");
                crate::computer::bootstrap::start_desktop(app.handle(), &app.state::<db::AppDatabase>().conn);
                computer_stage.complete();
                let broker_for_lifecycle = {
                    let cm_state = app.state::<ConnectionManager>();
                    let db_conn = app.state::<db::AppDatabase>().conn.clone();
                    let user_memory = app
                        .state::<std::sync::Arc<crate::user_memory::UserMemoryService>>()
                        .inner()
                        .clone();
                    let (
                        broker,
                        tokens,
                        feedback_config,
                        question_config,
                        session_info_config,
                    ) = crate::app_state::build_delegation_stack(
                        &cm_state,
                        db_conn.clone(),
                        effective_data_dir.clone(),
                    );
                    app.manage(broker.clone());
                    app.manage(tokens.clone());
                    app.manage(feedback_config.clone());
                    app.manage(question_config.clone());
                    app.manage(session_info_config.clone());

                    // Push persisted settings into the broker + feedback + question
                    // + session-info config before HTTP MCP starts accepting requests.
                    let broker_for_init = broker.clone();
                    let db_for_init = db_conn.clone();
                    let feedback_for_init = feedback_config.clone();
                    let question_for_init = question_config.clone();
                    let session_info_for_init = session_info_config.clone();
                    tauri::async_runtime::block_on(async move {
                        delegation_commands::apply_persisted_config(
                            &db_for_init,
                            &broker_for_init,
                        )
                        .await;
                        agent_concurrency_commands::apply_persisted_config(
                            &db_for_init,
                            &broker_for_init,
                        )
                        .await;
                        crate::commands::feedback::apply_persisted_feedback_config(
                            &db_for_init,
                            &feedback_for_init,
                        )
                        .await;
                        crate::commands::question::apply_persisted_question_config(
                            &db_for_init,
                            &question_for_init,
                        )
                        .await;
                        crate::commands::session_info::apply_persisted_session_info_config(
                            &db_for_init,
                            &session_info_for_init,
                        )
                        .await;
                    });

                    let listener_broker = broker.clone();
                    let listener = crate::acp::delegation::listener::DelegationListener::new(
                        listener_broker,
                        tokens,
                        std::sync::Arc::new(
                            crate::acp::manager::ConnectionManagerParentLookup {
                                manager: std::sync::Arc::new(cm_state.clone_ref()),
                            },
                        ),
                        std::sync::Arc::new(
                            crate::acp::manager::ConnectionManagerFeedbackLookup {
                                manager: std::sync::Arc::new(cm_state.clone_ref()),
                            },
                        ),
                        std::sync::Arc::new(
                            crate::acp::manager::ConnectionManagerQuestionLookup {
                                manager: std::sync::Arc::new(cm_state.clone_ref()),
                            },
                        ),
                        std::sync::Arc::new(
                            crate::commands::session_info::DbSessionInfoLookup::new(
                                std::sync::Arc::new(db::AppDatabase {
                                    conn: db_conn.clone(),
                                }),
                            ),
                        ),
                        std::sync::Arc::new(
                            crate::commands::iyw_account_profile::DbUserProfileAccess::new(
                                db_conn.clone(),
                            ),
                        ),
                        user_memory,
                        std::sync::Arc::new(
                            crate::commands::task_artifacts::DbTaskArtifactAccess::new(
                                std::sync::Arc::new(db::AppDatabase {
                                    conn: db_conn.clone(),
                                }),
                                crate::web::event_bridge::EventEmitter::Tauri(app.handle().clone()),
                            ),
                        ),
                        std::sync::Arc::new(
                            crate::acp::image_analysis::HostImageAnalysisService::new(
                                std::sync::Arc::new(cm_state.clone_ref()),
                                std::sync::Arc::new(db::AppDatabase {
                                    conn: db_conn.clone(),
                                }),
                            ),
                        ),
                        std::sync::Arc::new(
                            crate::acp::audio_transcription::HostAudioTranscriptionService::new(
                                std::sync::Arc::new(db::AppDatabase {
                                    conn: db_conn.clone(),
                                }),
                            ),
                        ),
                        std::sync::Arc::new(
                            crate::acp::automation_tools::AutomationAgentService::new(
                                std::sync::Arc::new(db::AppDatabase {
                                    conn: db_conn.clone(),
                                }),
                                crate::web::event_bridge::EventEmitter::Tauri(
                                    app.handle().clone(),
                                ),
                                effective_data_dir.clone(),
                            ),
                        ),
                        std::sync::Arc::new(
                            crate::acp::channel_tools::ChannelToolService::new(
                                std::sync::Arc::new(db::AppDatabase {
                                    conn: db_conn.clone(),
                                }),
                                app.state::<ChatChannelManager>().clone_ref(),
                            ),
                        ),
                        Some(
                            app.state::<crate::browser::BrowserSessionManager>()
                                .inner()
                                .clone(),
                        ),
                        std::sync::Arc::new(
                            crate::acp::ConnectionManagerChannelConfirmationLookup {
                                manager: std::sync::Arc::new(cm_state.clone_ref()),
                            },
                        ),
                    );
                    match tauri::async_runtime::block_on(
                        crate::acp::builtin_mcp::BuiltinMcpService::start(
                            listener,
                            db_conn.clone(),
                            cm_state.clone_ref(),
                        ),
                    ) {
                        Ok(service) => {
                            cm_state.install_builtin_mcp(service.client());
                            app.manage(service);
                        }
                        Err(error) => tracing::error!(
                            error = %error,
                            "[builtin_mcp] failed to start process HTTP MCP service; HTTP route unavailable"
                        ),
                    }
                    broker
                };

                // Start chat channel tasks only after the built-in HTTP MCP
                // startup attempt completes.
                {
                    let ccm = app.state::<ChatChannelManager>();
                    let broadcaster =
                        app.state::<std::sync::Arc<web::event_bridge::WebEventBroadcaster>>();
                    let db_conn = app.state::<db::AppDatabase>().conn.clone();
                    let data_dir = effective_data_dir.clone();
                    let ccm_ref = ccm.clone_ref();
                    let br = broadcaster.inner().clone();
                    let bus = app
                        .state::<std::sync::Arc<crate::acp::InternalEventBus>>()
                        .inner()
                        .clone();
                    let cm = app.state::<ConnectionManager>().clone_ref();
                    let emitter = web::event_bridge::EventEmitter::Tauri(app.handle().clone());
                    tauri::async_runtime::spawn(async move {
                        let recovery_manager = ccm_ref.clone_ref();
                        let recovery_db = db_conn.clone();
                        ccm_ref
                            .start_background(br, bus, db_conn, data_dir, cm, emitter)
                            .await;
                        crate::chat_channel::desktop_recovery::spawn(
                            recovery_manager,
                            recovery_db,
                        );
                    });
                }

                // Spawn the LifecycleSubscriber: persists cross-connection DB state
                // (external session ids, Agent titles, and turn outcomes) off the emit
                // hot path. `subscribe()` runs synchronously inside
                // `lifecycle_subscriber_task` before the future is returned, so the
                // subscribe-before-spawn invariant holds. The setup callback runs
                // outside any tokio runtime, so we use `tauri::async_runtime::spawn`.
                {
                    let db_conn = app.state::<db::AppDatabase>().conn.clone();
                    let cm = app.state::<ConnectionManager>().clone_ref();
                    let chat_channel_manager = app.state::<ChatChannelManager>().clone_ref();
                    let bus = app
                        .state::<std::sync::Arc<crate::acp::InternalEventBus>>()
                        .inner()
                        .clone();
                    let user_memory_harvest = app
                        .state::<std::sync::Arc<crate::user_memory::UserMemoryService>>()
                        .inner()
                        .clone();
                    tauri::async_runtime::spawn(crate::acp::lifecycle_subscriber_task(
                        db_conn,
                        cm,
                        chat_channel_manager,
                        bus,
                        Some(broker_for_lifecycle),
                        Some(user_memory_harvest),
                        Some(
                            app.state::<crate::browser::BrowserSessionManager>()
                                .inner()
                                .clone(),
                        ),
                    ));
                }

                match tauri::async_runtime::block_on(web::load_web_service_config(&db.conn)) {
                    Ok(config) if config.auto_start => {
                        let port = config.port.unwrap_or(web::DEFAULT_WEB_SERVICE_PORT);
                        let ws = app.state::<web::WebServerState>();
                        if let Err(err) =
                            tauri::async_runtime::block_on(web::do_start_web_server_tauri(
                                app.handle().clone(),
                                &ws,
                                config.port,
                                None,
                                config.token,
                            ))
                        {
                            tracing::error!("[WEB] auto-start failed: {err}");
                            notify_web_auto_start_failed(app.handle(), port, &err);
                        }
                    }
                    Ok(_) => {}
                    Err(err) => tracing::error!("[WEB] failed to load auto-start config: {err}"),
                }

                // Spawn the idle/stall/capacity sweep: connections abandoned
                // without an explicit disconnect are reaped, prompting sessions
                // whose agent went silent are cancelled, and idle resident
                // agent processes follow the persisted idle preference (finished
                // conversations reconnect on re-entry). The count preference is
                // read on every sweep, so settings changes apply without restart.
                // Environment values remain a fallback when metadata is unavailable.
                let idle_timeout = crate::acp::idle_timeout_from_env();
                let stall_timeout = crate::acp::prompt_stall_timeout_from_env();
                let max_idle = crate::acp::max_idle_connections_from_env();
                let cm = app.state::<ConnectionManager>().clone_ref();
                let sweep_db = app.state::<db::AppDatabase>().conn.clone();
                tauri::async_runtime::spawn(crate::acp::idle_sweep_task(
                    cm,
                    sweep_db,
                    idle_timeout,
                    stall_timeout,
                    max_idle,
                    std::time::Duration::from_secs(crate::acp::SWEEP_INTERVAL_SECS),
                ));

                // Keep installed Agent SDKs aligned with the registry while
                // every live Agent is idle. The shared storage lock serializes
                // this task with manual install, uninstall, and migration.
                tauri::async_runtime::spawn(crate::acp::agent_auto_update_task(
                    app.state::<ConnectionManager>().clone_ref(),
                    crate::db::AppDatabase {
                        conn: app.state::<crate::db::AppDatabase>().conn.clone(),
                    },
                    crate::web::event_bridge::EventEmitter::Tauri(app.handle().clone()),
                ));

                tauri::async_runtime::spawn(crate::commands::skill_market::auto_update_task(
                    crate::db::AppDatabase {
                        conn: app.state::<crate::db::AppDatabase>().conn.clone(),
                    },
                ));

                // Office watch preview servers: reap dead children + ref0
                // stragglers (live previews are never swept). Override via
                // `IYW_CLAW_OFFICE_WATCH_IDLE_TIMEOUT_SECS` (`0` disables).
                if let Some(idle_timeout) = crate::office_watch::idle_timeout_from_env() {
                    tauri::async_runtime::spawn(crate::office_watch::office_watch_idle_sweep_task(
                        idle_timeout,
                        std::time::Duration::from_secs(crate::office_watch::SWEEP_INTERVAL_SECS),
                    ));
                }

                // 防休眠跟随桌面进程，独立于调度引擎是否取得数据库所有权。
                app.manage(crate::automation::keep_awake::spawn(
                    app.state::<crate::db::AppDatabase>().conn.clone(),
                ));

                // Automation engine: drives manual + scheduled fires, settles
                // runs off the event bus, reconciles, and recovers on boot. One
                // per process; mirrored in `bin/iyw_claw_server.rs`.
                if let Some(engine) = crate::automation::build_engine(
                    crate::db::AppDatabase {
                        conn: app.state::<crate::db::AppDatabase>().conn.clone(),
                    },
                    app.state::<ConnectionManager>().clone_ref(),
                    crate::web::event_bridge::EventEmitter::Tauri(app.handle().clone()),
                    app.state::<std::sync::Arc<crate::acp::InternalEventBus>>()
                        .inner()
                        .clone(),
                    effective_data_dir.clone(),
                ) {
                    tauri::async_runtime::spawn(crate::automation::run_automation_engine(engine));
                    tauri::async_runtime::spawn(crate::commands::bot_groups::run_worker(
                        app.state::<db::AppDatabase>().conn.clone(),
                        app.state::<ConnectionManager>().clone_ref(),
                        (web::event_bridge::EventEmitter::Tauri(app.handle().clone()), effective_data_dir.clone()),
                    ));
                }

                // Single-window workspace: ensure the main window exists.
                // Workspace state (open folders, opened tabs, active tab) is
                // restored by the frontend via `list_open_folder_details` /
                // `list_opened_tabs` inside the main window.
                crate::logging::emergency::run_stage("main-window-create", || {
                    if app.get_webview_window("main").is_none() {
                        let url = main_window_entry_url(restore_installer_session);
                        let hide_for_autostart = desktop_commands::should_hide_on_autostart();
                        tracing::info!(
                            target: "iyw_claw_startup",
                            hide_for_autostart,
                            "resolved initial main window visibility"
                        );
                        let builder = tauri::WebviewWindowBuilder::new(app, "main", url)
                            .title(crate::brand::name())
                            .inner_size(1260.0, 860.0)
                            .min_inner_size(400.0, 600.0)
                            .visible(!hide_for_autostart);
                        let window = windows::apply_platform_window_style(builder).build()?;
                        if let Err(error) =
                            crate::webview_permissions::install_main_microphone_permission(&window)
                        {
                            tracing::warn!(
                                error = %error,
                                "main WebView microphone permission setup failed"
                            );
                        }
                        windows::post_window_setup(&window);
                        if hide_for_autostart {
                            crate::webview_memory::note_hidden(app.handle());
                        }
                    }
                    Ok::<(), tauri::Error>(())
                })?;
                if !desktop_commands::should_hide_on_autostart() {
                    windows::consume_pending_main_window_show(app.handle());
                    crate::share_deep_link::navigate_pending(app.handle());
                }

                crate::logging::emergency::write_event(
                    "startup_ready",
                    "ok",
                    "runtime",
                    None,
                );
                tracing::info!(
                    target: "iyw_claw_startup",
                    event = "startup_ready",
                    "desktop startup completed"
                );
                // Prewarm is deliberately scheduled after the window is usable and
                // after startup maintenance has had a chance to release its DB
                // writes. The bounded wait keeps a stuck maintenance task from
                // blocking prewarm forever.
                let runtime_prewarm_manager = app.state::<ConnectionManager>().clone_ref();
                tauri::async_runtime::spawn(async move {
                    let wait_started = std::time::Instant::now();
                    let maintenance = tokio::time::timeout(
                        std::time::Duration::from_secs(30),
                        startup_maintenance_ready_rx,
                    )
                    .await;
                    let wait_outcome = match maintenance {
                        Ok(Ok(())) => "maintenance_ready",
                        Ok(Err(_)) => "maintenance_channel_closed",
                        Err(_) => "maintenance_timeout",
                    };
                    tracing::info!(
                        wait_outcome,
                        wait_ms = wait_started.elapsed().as_millis(),
                        "[ACP][startup] 星河与远山运行时预热门已释放"
                    );
                    runtime_prewarm_manager.prewarm_primary_agents().await;
                });
                setup_stage.complete();
                crate::logging::emergency::set_process_stage("runtime");
                Ok(())
            })
            .on_menu_event(|app, event| {
                let id = event.id().as_ref().to_string();

                // Tray menu items act in Rust directly: showing the
                // workspace and quitting are both pure runtime concerns
                // with no UI state to coordinate.
                if id.starts_with(windows::TRAY_MENU_ID_PREFIX) {
                    let emit_tray_action = |action: &str, folder_id: Option<i32>| {
                        windows::show_main_window(app);
                        let mut payload = serde_json::json!({ "action": action });
                        if let Some(folder_id) = folder_id {
                            payload["folderId"] = serde_json::json!(folder_id);
                        }
                        if let Err(error) = app.emit_to("main", windows::TRAY_ACTION_EVENT, payload)
                        {
                            tracing::warn!(action, error = %error, "[Tray] failed to signal main window");
                        }
                    };
                    match id.as_str() {
                        windows::TRAY_MENU_ID_OPEN => emit_tray_action("open", None),
                        windows::TRAY_MENU_ID_NEW => emit_tray_action("new", None),
                        windows::TRAY_MENU_ID_SETTINGS => emit_tray_action("settings", None),
                        windows::TRAY_MENU_ID_UPDATE => emit_tray_action("update", None),
                        windows::TRAY_MENU_ID_QUIT => crate::desktop_shutdown::request_exit(app),
                        _ if id.starts_with(windows::TRAY_MENU_ID_RECENT_PREFIX) => {
                            let Some(folder_id) = id
                                .strip_prefix(windows::TRAY_MENU_ID_RECENT_PREFIX)
                                .and_then(|raw| raw.parse::<i32>().ok())
                            else {
                                return;
                            };
                            emit_tray_action("recent", Some(folder_id));
                        }
                        _ => {}
                    }
                    return;
                }

                let _ = id;
            })
            .on_window_event(|window, event| {
                let label = window.label().to_string();
                crate::update::silent_safety::note_window_event(&label, event);

                if label == "main" && matches!(event, tauri::WindowEvent::Focused(true)) {
                    crate::update::scheduler::wake_for_focus(window.app_handle());
                }

                if (label == "settings" || label.starts_with("remote-settings-"))
                    && matches!(event, tauri::WindowEvent::Destroyed)
                {
                    let app = window.app_handle();
                    if let Some(state) = app.try_state::<windows::SettingsWindowState>() {
                        windows::restore_windows_after_settings(app, &state, &label);
                    }
                }

                if (label.starts_with("commit-") || label.starts_with("remote-commit-"))
                    && matches!(
                        event,
                        tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
                    )
                {
                    let app = window.app_handle();
                    if let Some(state) = app.try_state::<windows::CommitWindowState>() {
                        windows::restore_window_after_commit(app, &state, &label);
                    }
                }

                if (label.starts_with("merge-") || label.starts_with("remote-merge-"))
                    && matches!(
                        event,
                        tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
                    )
                {
                    let app = window.app_handle();
                    if let Some(state) = app.try_state::<windows::MergeWindowState>() {
                        windows::restore_window_after_merge(app, &state, &label);
                    }
                    if label.starts_with("merge-") {
                        let app_clone = window.app_handle().clone();
                        let label_clone = label.clone();
                        tauri::async_runtime::spawn(async move {
                            windows::cleanup_dangling_merge(&app_clone, &label_clone).await;
                        });
                    }
                }

                if label.starts_with("browser-") {
                    match event {
                        tauri::WindowEvent::CloseRequested { api, .. } => {
                            tracing::info!(
                                target: "iyw_claw_browser",
                                window_label = %label,
                                "detached browser window close requested"
                            );
                            api.prevent_close();
                            browser_commands::handle_browser_window_close_requested(
                                window.app_handle().clone(),
                                label.clone(),
                            );
                            return;
                        }
                        tauri::WindowEvent::Destroyed => {
                            browser_commands::handle_browser_window_destroyed(
                                window.app_handle().clone(),
                                label.clone(),
                            );
                            return;
                        }
                        _ => {}
                    }
                }

                if label == "main" {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        if !crate::desktop_shutdown::is_quitting() {
                            api.prevent_close();
                            match desktop_commands::handle_main_close_request(window.app_handle()) {
                                desktop_commands::CloseRequestOutcome::Prompt(payload) => {
                                    if let Err(error) = window.app_handle().emit_to(
                                        "main",
                                        desktop_commands::MAIN_CLOSE_REQUESTED_EVENT,
                                        payload,
                                    ) {
                                        tracing::error!(
                                            error = %error,
                                            "[window] failed to show close behavior prompt"
                                        );
                                        desktop_commands::cancel_main_close();
                                        crate::desktop_shutdown::request_exit(window.app_handle());
                                    }
                                }
                                desktop_commands::CloseRequestOutcome::Ignored => {}
                                desktop_commands::CloseRequestOutcome::Completed => {}
                            }
                            return;
                        }
                    }
                }
                if matches!(event, tauri::WindowEvent::Destroyed) {
                    windows::conversation_window::window_destroyed(window.app_handle(), &label);
                    crate::native_page::close_owner(window.label());
                    let app = window.app_handle();
                    if let Some(state) = app.try_state::<realtime_voice_commands::RealtimeVoiceState>() {
                        let state = state.inner().clone();
                        let label = label.clone();
                        tauri::async_runtime::spawn(async move {
                            state.cancel_window(&label).await;
                        });
                    }
                }
            })
            .on_page_load(|webview, payload| {
                if payload.event() == tauri::webview::PageLoadEvent::Started {
                    crate::update::silent_safety::reset_window(webview.label());
                }
            })
            .invoke_handler(tauri::generate_handler![
                crate::computer::bootstrap::computer_available,
                crate::commands::computer::computer_status,
                crate::commands::computer::computer_request_permission,
                crate::commands::computer::computer_open_permission_settings,
                crate::commands::computer::computer_reveal_helper,
                crate::commands::computer::computer_list_shareable_windows,
                crate::commands::computer::computer_window_thumbnail,
                crate::commands::computer::computer_share_window,
                crate::commands::computer::computer_share_windows,
                crate::commands::computer::computer_shared_state,
                crate::commands::computer::computer_share_screen,
                crate::commands::computer::computer_share_app,
                crate::commands::computer::computer_revoke_all,
                crate::commands::computer::computer_stop,
                crate::commands::computer::computer_stop_key_status,
                crate::commands::computer::computer_driver_info,
                crate::commands::computer::computer_driver_install,
                crate::commands::computer::computer_driver_uninstall,
                crate::commands::computer::computer_indicator_fit,
                crate::commands::computer_tools::get_computer_tools_settings,
                crate::commands::computer_tools::set_computer_tools_settings,
                crate::commands::computer_tools::set_computer_tools_enabled,
                crate::commands::computer_tools::set_computer_tools_preferences,
                conversations::list_conversations,
                conversations::get_conversation,
                conversations::list_all_conversations,
                conversations::list_conversations_page,
                conversations::list_child_conversations,
                conversations::list_opened_tabs,
                conversations::save_opened_tabs,
                conversations::import_local_conversations,
                conversations::get_folder_conversation,
                crate::commands::conversation_share::conversation_share_action,
                conversations::get_conversation_verifications,
                conversations::get_conversation_context_primer,
                conversations::get_conversation_continuation_primer,
                conversations::list_folders,
                conversations::get_stats,
                conversations::get_sidebar_data,
                usage_commands::get_usage_dashboard,
                conversations::create_conversation,
                conversations::create_chat_conversation,
                conversations::create_chat_dir,
                crate::commands::bot_groups::list_bot_profiles,
                crate::commands::bot_groups::create_bot_profile,
                crate::commands::bot_groups::update_bot_profile,
                crate::commands::bot_groups::list_bot_groups,
                crate::commands::bot_groups::get_conversation_bot_group,
                crate::commands::bot_groups::add_conversation_bot,
                crate::commands::bot_groups::create_bot_group,
                crate::commands::bot_groups::update_bot_group,
                crate::commands::bot_groups::add_bot_group_member,
                crate::commands::bot_groups::remove_bot_group_member,
                crate::commands::bot_groups::create_bot_group_topic,
                crate::commands::bot_groups::list_bot_group_messages,
                crate::commands::bot_groups::bot_group_start_run,
                crate::commands::bot_groups::bot_group_get_active_runs,
                crate::commands::bot_groups::bot_group_get_run_history,
                crate::commands::bot_groups::bot_group_stop_run,
                chat_attachment_commands::stage_chat_attachment,
                crate::commands::native_share::native_share_list,
                crate::commands::native_share::native_share_prepare,
                crate::commands::native_share::native_share_complete,
                crate::commands::native_share::native_share_import,
                crate::commands::native_share::native_share_status,
                crate::commands::native_share::native_share_register,
                chat_attachment_commands::stage_chat_attachment_bytes,
                chat_image_commands::prepare_chat_image,
                crate::commands::conversation_file::prepare_conversation_file,
                conversations::update_conversation_status,
                conversations::update_conversation_model,
                conversations::update_conversation_title,
                conversations::update_conversation_pinned,
                conversations::delete_conversation,
                folders::load_folder_history,
                folders::get_folder,
                folders::list_open_folder_details,
                folders::list_all_folder_details,
                folders::open_folder,
                folders::open_worktree_folder,
                folders::resolve_worktree_folder,
                folders::open_folder_by_id,
                folders::remove_folder_from_workspace,
                folders::reorder_folders,
                folders::update_folder_color,
                folders::update_folder_default_agent,
                folders::add_folder_to_history,
                folders::remove_folder_from_history,
                folders::create_folder_directory,
                folders::get_git_branch,
                folders::get_git_head,
                folders::git_init,
                folders::git_pull,
                folders::git_start_pull_merge,
                folders::git_has_merge_head,
                folders::git_fetch,
                folders::git_push_info,
                folders::git_push,
                folders::git_new_branch,
                folders::git_worktree_add,
                folders::git_checkout,
                folders::git_reset,
                folders::git_list_branches,
                folders::git_stash_push,
                folders::git_stash_pop,
                folders::git_stash_list,
                folders::git_stash_apply,
                folders::git_stash_drop,
                folders::git_stash_clear,
                folders::git_stash_show,
                folders::git_status,
                folders::git_is_tracked,
                folders::git_diff,
                folders::git_diff_with_branch,
                folders::git_show_diff,
                folders::git_show_file,
                folders::git_commit,
                folders::git_rollback_file,
                folders::git_add_files,
                folders::git_list_all_branches,
                folders::git_list_remotes,
                folders::git_fetch_remote,
                folders::git_add_remote,
                folders::git_remove_remote,
                folders::git_set_remote_url,
                folders::git_merge,
                folders::git_rebase,
                folders::git_delete_branch,
                folders::git_delete_remote_branch,
                folders::git_list_conflicts,
                folders::git_conflict_file_versions,
                folders::git_resolve_conflict,
                folders::git_abort_operation,
                folders::git_continue_operation,
                workspace_state_commands::start_workspace_state_stream,
                workspace_state_commands::stop_workspace_state_stream,
                workspace_state_commands::get_workspace_snapshot,
                folders::get_home_directory,
                folders::list_directory_entries,
                folders::list_directory_with_files,
                folders::get_file_tree,
                folders::read_file_base64,
                crate::preview_resources::desktop::open_preview_resource,
                crate::office_watch::preview_session::open_office_preview,
                crate::office_watch::preview_session::close_office_preview,
                crate::office_watch::preview_session::renew_office_preview,
                crate::preview_resources::desktop::close_preview_resource,
                crate::preview_resources::desktop::renew_preview_resource,
                crate::preview_resources::remote::open_remote_preview_resource,
                crate::preview_resources::remote::close_remote_preview_resource,
                crate::preview_resources::remote::renew_remote_preview_resource,
                folders::read_workspace_file_base64,
                folders::workspace_file_exists,
                folders::read_file_preview,
                folders::read_file_for_edit,
                folders::save_file_content,
                folders::save_file_copy,
                folders::rename_file_tree_entry,
                folders::delete_file_tree_entry,
                folders::create_file_tree_entry,
                folders::git_log,
                folders::git_commit_branches,
                windows::open_devtools,
                windows::open_folder_window,
                windows::open_commit_window,
                windows::open_settings_window,
                windows::conversation_window::open_conversation_window,
                windows::conversation_window::get_conversation_window_transfer,
                windows::conversation_window::ready_conversation_window,
                windows::conversation_window::commit_conversation_window,
                windows::conversation_window::finish_conversation_window,
                windows::plugin_window::open_plugin_panel_window,
                windows::plugin_window::plugin_panel_window_ready,
                windows::open_merge_window,
                windows::open_stash_window,
                windows::open_push_window,
                remote_workspace_commands::list_remote_workspace_connections,
                remote_workspace_commands::create_remote_workspace_connection,
                remote_workspace_commands::update_remote_workspace_connection,
                remote_workspace_commands::delete_remote_workspace_connection,
                remote_workspace_commands::test_remote_workspace_connection,
                remote_workspace_commands::get_remote_workspace_connection,
                remote_workspace_commands::reorder_remote_workspace_connections,
                remote_workspace_commands::open_remote_workspace,
                remote_proxy_commands::remote_http_call,
                remote_proxy_commands::remote_read_display_asset,
                remote_proxy_commands::remote_upload_attachment,
                remote_proxy_commands::remote_upload_chat_image_path,
                remote_chat_image_upload_commands::remote_chat_image_upload_begin,
                remote_chat_image_upload_commands::remote_chat_image_upload_append,
                remote_chat_image_upload_commands::remote_chat_image_upload_finish,
                remote_chat_image_upload_commands::remote_chat_image_upload_abort,
                remote_proxy_commands::remote_upload_workspace_paths,
                remote_proxy_commands::remote_cancel_workspace_transfer,
                remote_proxy_commands::remote_download_workspace_file,
                remote_proxy_commands::remote_download_workspace_dir,
                remote_proxy_commands::read_local_file_for_upload,
                remote_proxy_commands::remote_ws_subscribe,
                remote_proxy_commands::remote_ws_unsubscribe,
                remote_proxy_commands::remote_ws_send_text,
                windows::focus_conversation,
                windows::update_traffic_light_position,
                windows::update_appearance_mode,
                windows::set_tray_locale,
                windows::refresh_tray_menu_command,
                crate::brand::policy::refresh_brand_policy,
                crate::brand::policy::current_brand_policy,
                app_update_commands::report_update_display,
                app_update_commands::app_update_state,
                app_update_commands::report_app_update_safety,
                app_update_commands::check_app_update,
                app_update_commands::get_app_release_history,
                app_update_commands::get_app_update_preferences,
                app_update_commands::update_app_update_preferences,
                app_update_commands::skip_app_update,
                app_update_commands::remind_app_update_later,
                app_update_commands::perform_app_update,
                app_update_commands::restart_app,
                app_update_commands::relaunch_app,
                skill_market_commands::skill_market_list,
                skill_market_commands::skill_market_categories,
                skill_market_commands::skill_market_check_updates,
                skill_market_commands::skill_market_detail,
                skill_market_commands::skill_market_list_versions,
                skill_market_commands::skill_market_publish,
                skill_market_commands::skill_market_check_publication,
                skill_market_commands::skill_market_add_version,
                skill_market_commands::skill_market_update_metadata,
                skill_market_commands::skill_market_delete,
                skill_market_commands::skill_market_install,
                skill_market_commands::skill_market_uninstall,
                skill_market_commands::skill_market_rebuild_artifact,
                plugin_apps_commands::plugin_app_open,
                plugin_apps_commands::plugin_app_catalog,
                plugin_apps_commands::plugin_app_sync,
                plugin_apps_commands::plugin_app_launch,
                plugin_apps_commands::plugin_app_draft,
                plugin_apps_commands::plugin_openfilm_studio,
                plugin_apps_commands::plugin_app_message,
                plugin_apps_commands::plugin_app_teardown,
                scenarios_commands::scenarios_catalog,
                scenario_case_commands::scenario_cases_catalog,
                scenario_case_commands::scenario_case_detail,
                iyw_account_commands::iyw_account_auth,
                iyw_account_commands::iyw_account_get_wechat_qrcode,
                iyw_account_commands::iyw_account_poll_wechat_login,
                iyw_account_commands::iyw_account_login_with_password,
                iyw_account_commands::iyw_account_get_profile,
                iyw_account_commands::iyw_account_list_models,
                iyw_account_commands::iyw_account_logout,
                announcement_commands::iyw_announcements_list,
                announcement_commands::iyw_announcements_state_get,
                announcement_commands::iyw_announcements_mark_read,
                announcement_commands::iyw_announcements_dismiss_today,
                crate::commands::knowledge::knowledge_folders,
                crate::commands::knowledge::knowledge_files,
                crate::commands::knowledge::knowledge_selection_get,
                crate::commands::knowledge::knowledge_selection_set,
                crate::commands::knowledge::library_commands::knowledge_library_folders,
                crate::commands::knowledge::library_commands::knowledge_library_files,
                crate::commands::knowledge::library_commands::knowledge_library_refresh,
                crate::commands::knowledge::library_commands::knowledge_library_file_update,
                crate::commands::knowledge::library_commands::knowledge_library_file_delete,
                crate::commands::knowledge::library_commands::knowledge_library_points,
                crate::commands::knowledge::library_commands::knowledge_library_point_create,
                crate::commands::knowledge::library_commands::knowledge_library_point_update,
                crate::commands::knowledge::library_commands::knowledge_library_point_delete,
                crate::commands::knowledge::library_commands::knowledge_upload_begin,
                crate::commands::knowledge::library_commands::knowledge_upload_append,
                crate::commands::knowledge::library_commands::knowledge_upload_start,
                crate::commands::knowledge::library_commands::knowledge_upload_status,
                crate::commands::knowledge::library_commands::knowledge_upload_abort,
                realtime_voice_commands::realtime_voice_start,
                realtime_voice_commands::realtime_voice_push_audio,
                realtime_voice_commands::realtime_voice_finish,
                realtime_voice_commands::realtime_voice_cancel,
                crate::commands::intelligent_ui::get_intelligent_ui_settings,
                crate::commands::intelligent_ui::set_intelligent_ui_settings,
                crate::commands::intelligent_ui::read_intelligent_ui_states,
                crate::commands::intelligent_ui::save_intelligent_ui_state,
                system_settings::get_system_proxy_settings,
                crate::commands::network_diagnostics::desktop::inspect_desktop_network,
                crate::commands::network_diagnostics::host::inspect_request_host,
                crate::commands::network_diagnostics::get_network_traffic,
                crate::commands::network_diagnostics::measure_network_speed,
                system_settings::update_system_proxy_settings,
                system_settings::get_system_language_settings,
                system_settings::update_system_language_settings,
                system_settings::get_system_rendering_settings,
                system_settings::update_system_rendering_settings,
                system_settings::get_keep_awake_enabled,
                system_settings::set_keep_awake_enabled,
                system_settings::get_skill_auto_update_settings,
                system_settings::update_skill_auto_update_settings,
                desktop_commands::get_pending_main_close_request,
                desktop_commands::complete_main_close,
                desktop_commands::cancel_main_close,
                performance_commands::get_performance_stats,
                performance_commands::end_agent_runtime_session,
                idle_agent_settings::get_idle_agent_settings,
                idle_agent_settings::set_idle_agent_settings,
                agent_storage_commands::get_agent_storage_status,
                agent_storage_commands::validate_agent_storage_root,
                agent_storage_commands::initialize_agent_storage,
                agent_storage_commands::update_agent_profile_override,
                agent_storage_commands::migrate_agent_storage,
                logging_commands::get_log_settings,
                logging_commands::set_log_settings,
                logging_commands::get_recent_logs,
                logging_commands::list_log_files,
                logging_commands::open_logs_dir,
                crate::commands::frontend_log::report_frontend_event,
                crate::commands::log_report::get_log_report_context,
                crate::commands::log_report::submit_log_report,
                delegation_commands::resume::resume_delegation,
                delegation_commands::get_delegation_settings,
                delegation_commands::set_delegation_settings,
                agent_concurrency_commands::get_agent_concurrency_settings,
                agent_concurrency_commands::set_agent_concurrency_settings,
                feedback_commands::get_feedback_settings,
                feedback_commands::set_feedback_settings,
                feedback_commands::submit_session_feedback,
                agent_input_commands::submit_agent_input,
                agent_input_commands::queue_agent_input,
                agent_input_commands::list_agent_inputs,
                agent_input_commands::delete_agent_input,
                agent_input_commands::retry_agent_input,
                agent_input_commands::reorder_agent_inputs,
                agent_input_commands::force_agent_inputs_through,
                crate::commands::agent_input_edit::revise_agent_input,
                agent_input_commands::resume_agent_inputs,
                question_commands::get_question_settings,
                question_commands::set_question_settings,
                session_info_commands::get_session_info_settings,
                session_info_commands::set_session_info_settings,
                task_artifact_commands::list_task_artifacts,
                task_artifact_commands::delete_task_artifacts,
                crate::commands::artifact_notifications::get_artifact_notification_mode,
                crate::commands::artifact_notifications::set_artifact_notification_mode,
                crate::commands::artifact_notifications::list_artifact_channel_targets,
                crate::commands::artifact_notifications::send_artifact_to_channels,
                task_artifact_commands::copy_file_to_clipboard,
                task_artifact_commands::open_path_with_picker,
                session_config_commands::get_session_config_reconcile_diagnostics,
                user_memory_commands::append_user_memory_direct,
                user_memory_commands::correct_user_memory,
                user_memory_commands::get_user_memory_settings,
                crate::commands::user_memory_entries::list_user_memory_entries,
                crate::commands::user_memory_entries::set_user_memory_entry_status,
                crate::commands::user_memory_entries::preview_memory_governance,
                crate::commands::user_memory_entries::apply_memory_governance,
                crate::commands::user_memory_entries::forget_user_memory,
                crate::commands::user_memory_entries::clear_user_memory,
                crate::commands::user_memory_entries::get_user_memory_semantic_status,
                crate::commands::user_memory_entries::get_user_memory_retrieval_models,
                crate::commands::user_memory_entries::set_user_memory_cloud_config,
                crate::commands::user_memory_entries::set_user_memory_semantic_enabled,
                crate::commands::user_memory_maintenance::get_user_memory_maintenance,
                crate::commands::user_memory_maintenance::run_user_memory_maintenance,
                crate::commands::user_memory_maintenance::resolve_user_memory_review,
                crate::commands::user_memory_maintenance::preview_user_memory_migration,
                crate::commands::user_memory_maintenance::reconcile_user_memory_migration,
                crate::commands::user_memory_authority::get_user_memory_authority,
                crate::commands::user_memory_authority::prepare_user_memory_authority,
                crate::commands::user_memory_authority::activate_user_memory_authority,
                crate::commands::user_memory_authority::get_user_memory_history,
                crate::commands::user_memory_authority::get_user_memory_receipts,
                crate::commands::user_memory_authority::record_memory_recall_feedback,
                crate::commands::user_memory_authority::get_memory_effectiveness,
                crate::commands::user_memory_reconcile::get_user_memory_reconciliation,
                crate::commands::user_memory_reconcile::resolve_user_memory_file,
                crate::commands::user_memory_reconcile::restore_user_memory_authority,
                crate::commands::user_memory_entries::prepare_user_memory_semantic,
                crate::commands::user_memory_entries::preview_user_memory_semantic,
                crate::commands::user_memory_learning::get_user_memory_learning,
                crate::commands::user_memory_learning::set_user_memory_learning,
                crate::commands::user_memory_learning::refresh_user_memory_views,
                user_memory_commands::update_user_memory_settings,
                user_memory_commands::list_user_memory_candidates,
                user_memory_commands::resolve_user_memory_candidate,
                user_memory_commands::delete_user_memory_candidate,
                user_memory_commands::get_user_memory_harvest_status,
                user_memory_commands::rescan_user_memory_harvest,
                user_memory_commands::rebuild_user_memory_candidate_index,
                version_control::detect_git,
                version_control::test_git_path,
                version_control::get_git_settings,
                version_control::update_git_settings,
                version_control::get_github_accounts,
                version_control::validate_github_token,
                version_control::update_github_accounts,
                version_control::save_account_token,
                version_control::get_account_token,
                version_control::delete_account_token,
                acp_commands::acp_preflight,
                acp_commands::acp_connect,
                crate::commands::acp_prepared::acp_prepare_session,
                crate::commands::acp_prepared::acp_cancel_prepared_session,
                crate::commands::acp_prepared::acp_reserve_prepared_workspace,
                acp_commands::acp_prompt,
                acp_commands::acp_set_mode,
                acp_commands::acp_set_config_option,
                acp_commands::acp_describe_agent_options,
                acp_commands::acp_cancel,
                crate::commands::runtime_tasks::acp_runtime_tasks,
                crate::commands::runtime_tasks::acp_runtime_task_detail,
                crate::commands::runtime_tasks::acp_control_runtime_task,
                acp_commands::acp_fork,
                acp_commands::list_permission_decisions,
                acp_commands::acp_side_question,
                acp_commands::acp_respond_permission,
                acp_commands::acp_answer_question,
                acp_commands::acp_respond_html,
                acp_commands::acp_respond_channel_confirmation,
                acp_commands::acp_disconnect,
                acp_commands::acp_disconnect_for_replacement,
                acp_commands::acp_disconnect_for_replacement_detailed,
                acp_commands::acp_touch_connection,
                acp_commands::acp_list_connections,
                acp_commands::acp_get_session_snapshot,
                acp_commands::acp_get_session_snapshot_by_conversation,
                acp_commands::acp_find_connection_for_conversation,
                acp_commands::acp_list_agents,
                agent_version_center_tauri::agent_version_center_snapshot,
                agent_version_center_tauri::agent_version_center_refresh,
                agent_version_center_tauri::agent_version_center_agent_history,
                agent_version_center_tauri::agent_version_center_tool_history,
                agent_version_center_tauri::agent_version_center_set_agent_pin,
                agent_version_center_tauri::agent_version_center_set_tool_pin,
                agent_version_center_tauri::agent_version_center_install_tool,
                agent_version_center_tauri::agent_version_center_install_agent,
                agent_version_center_tauri::agent_version_center_switch_agent,
                agent_version_center_tauri::agent_version_center_rollback_agent,
                capability_policy_tauri::capability_policy_snapshot,
                capability_policy_tauri::capability_policy_refresh,
                capability_policy_tauri::capability_preference_list,
                capability_policy_tauri::capability_preference_set,
                capability_policy_tauri::capability_policy_decision,
                acp_commands::acp_get_agent_status,
                acp_commands::acp_clear_binary_cache,
                acp_commands::acp_download_agent_binary,
                acp_commands::acp_install_uv_tool,
                acp_commands::acp_detect_agent_local_version,
                acp_commands::acp_prepare_npx_agent,
                acp_commands::acp_uninstall_agent,
                acp_commands::acp_update_agent_preferences,
                acp_commands::acp_update_agent_env,
                acp_commands::acp_update_agent_config,
                acp_commands::acp_update_hermes_config,
                acp_commands::acp_update_kimi_code_config,
                acp_commands::acp_fetch_kimi_models,
                acp_commands::acp_update_pi_config,
                acp_commands::acp_load_pi_config,
                acp_commands::acp_validate_pi_command,
                acp_commands::acp_install_pi_binary,
                acp_commands::acp_uninstall_pi_binary,
                acp_commands::acp_open_hermes_setup_terminal,
                acp_commands::acp_reveal_hermes_home,
                acp_commands::acp_reorder_agents,
                acp_commands::acp_list_agent_skills,
                acp_commands::acp_read_agent_skill,
                acp_commands::acp_take_over_agent_skill,
                acp_commands::acp_save_agent_skill,
                acp_commands::acp_set_agent_skill_enabled,
                skill_inventory_commands::skill_inventory_list,
                skill_inventory_commands::skill_activation_set,
                skill_inventory_commands::skill_take_over,
                skill_inventory_commands::skill_reconcile,
                acp_commands::acp_delete_agent_skill,
                acp_commands::opencode_list_plugins,
                acp_commands::opencode_provider_catalog,
                acp_commands::opencode_install_plugins,
                acp_commands::opencode_uninstall_plugin,
                acp_commands::codex_request_device_code,
                acp_commands::codex_poll_device_code,
                managed_skills_commands::managed_skills_get_global_state,
                managed_skills_commands::managed_skills_set_global_enabled,
                managed_skills_commands::managed_skills_get_family_state,
                managed_skills_commands::managed_skills_set_skill_enabled,
                managed_skills_commands::managed_skills_reconcile_family,
                system_skills_commands::system_skills_update_state,
                system_skills_commands::system_skills_check_update,
                system_skills_commands::system_skills_apply_update,
                system_skills_commands::system_skills_rollback,
                experts_commands::experts_list,
                experts_commands::experts_get_install_status,
                experts_commands::experts_list_all_install_statuses,
                experts_commands::experts_link_to_agent,
                experts_commands::experts_unlink_from_agent,
                experts_commands::experts_apply_links,
                experts_commands::experts_read_content,
                experts_commands::experts_open_central_dir,
                internet_tools_commands::internet_tools_detect,
                internet_tools_commands::internet_tool_install,
                internet_tools_commands::internet_tool_uninstall,
                internet_tools_commands::internet_tools_sync_skills,
                internet_tools_commands::internet_tools_list_skills,
                internet_tools_commands::internet_tools_read_skill,
                internet_tools_commands::internet_tools_agent_reach_doctor,
                internet_tools_commands::internet_tools_opencli_doctor,
                internet_tools_commands::internet_tools_prepare_extension,
                internet_tools_commands::internet_tools_open_extension_settings,
                internet_tools_commands::internet_tools_configure_agent_reach,
                internet_tools_commands::internet_tools_import_browser,
                internet_tools_commands::internet_tools_install_channels,
                office_tools_commands::officecli_detect,
                office_tools_commands::officecli_bootstrap,
                runtime_bootstrap_commands::runtime_bootstrap,
                runtime_bootstrap_commands::bootstrap_init_status,
                runtime_bootstrap_commands::bootstrap_initialize,
                office_tools_commands::officecli_install,
                office_tools_commands::officecli_uninstall,
                office_tools_commands::officecli_list_skills,
                office_tools_commands::officecli_sync_skills,
                office_tools_commands::officecli_skill_link_to_agent,
                office_tools_commands::officecli_skill_unlink_from_agent,
                office_tools_commands::officecli_skill_get_install_status,
                office_tools_commands::officecli_skill_list_all_install_statuses,
                office_tools_commands::officecli_skill_apply_links,
                office_tools_commands::officecli_skill_read_content,
                office_tools_commands::officecli_render_html,
                office_tools_commands::start_office_watch,
                office_tools_commands::stop_office_watch,
                folder_commands::list_folder_commands,
                folder_commands::create_folder_command,
                folder_commands::update_folder_command,
                folder_commands::delete_folder_command,
                folder_commands::reorder_folder_commands,
                folder_commands::bootstrap_folder_commands_from_package_json,
                quick_messages_commands::quick_messages_list,
                quick_messages_commands::quick_messages_create,
                quick_messages_commands::quick_messages_update,
                quick_messages_commands::quick_messages_delete,
                quick_messages_commands::quick_messages_reorder,
                automation_commands::automation_list,
                automation_commands::automation_template_list,
                automation_commands::automation_get,
                automation_commands::automation_runs,
                automation_commands::automation_create,
                automation_commands::automation_update,
                automation_commands::automation_set_enabled,
                automation_commands::automation_delete,
                automation_commands::automation_mark_seen,
                automation_commands::automation_compute_next_run,
                automation_draft_commands::automation_draft_from_conversation,
                automation_commands::automation_run_now,
                automation_commands::automation_cancel_run,
                crate::commands::automation_runs::automation_run_history,
                crate::commands::automation_runs::automation_retry_run,
                crate::commands::automation_runs::automation_retry_runs,
                crate::commands::automation_runs::automation_get_run,
                terminal_commands::terminal_spawn,
                terminal_commands::terminal_write,
                terminal_commands::terminal_resize,
                terminal_commands::terminal_kill,
                terminal_commands::terminal_list,
                mcp_commands::mcp_scan_local,
                crate::commands::mcp_conversation::mcp_conversation_get,
                crate::commands::mcp_oauth::mcp_oauth_begin,
                crate::commands::mcp_install::mcp_market_install_begin,
                crate::commands::mcp_install::mcp_market_install_list,
                crate::commands::mcp_install::mcp_market_install_status,
                crate::commands::mcp_install::mcp_market_install_cancel,
                crate::commands::mcp_oauth::mcp_oauth_status,
                crate::commands::mcp_oauth::mcp_oauth_cancel,
                crate::commands::mcp_check::mcp_connector_check,
                crate::commands::mcp_cli::mcp_cli_begin,
                crate::commands::mcp_cli::mcp_cli_cancel,
                crate::commands::mcp_cli::mcp_cli_logout,
                crate::commands::plugin_preparation::plugin_preparation_get,
                crate::commands::plugin_preparation::configuration::plugin_preparation_configure,
                crate::commands::plugin_recovery::plugin_recovery_inspect,
                crate::commands::plugin_recovery::apply::plugin_recovery_apply,
                crate::commands::skill_market::plugin_history::plugin_versions_list,
                crate::commands::skill_market::plugin_history::plugin_version_inspect,
                crate::commands::skill_market::plugin_history::plugin_version_apply,
                crate::commands::skill_market::plugin_remove::plugin_remove_inspect,
                crate::commands::skill_market::plugin_remove::plugin_remove_apply,
                crate::commands::skill_market::plugin_remove::plugin_remove_status,
                crate::commands::skill_market::plugin_remove::plugin_remove_cleanup,
                crate::commands::skill_market::plugin_remove::plugin_remove_recover,
                crate::commands::plugin_preparation::account::plugin_preparation_account,
                crate::commands::plugin_preparation::mutation::plugin_preparation_approve,
                crate::commands::plugin_preparation::mutation::plugin_preparation_disable,
                crate::commands::plugin_preparation::mutation::plugin_preparation_check,
                crate::commands::mcp_conversation::mcp_conversation_set,
                mcp_commands::mcp_list_marketplaces,
                mcp_commands::mcp_search_marketplace,
                crate::commands::mcp::market_user::connector_market_user_request,
                mcp_commands::mcp_get_marketplace_server_detail,
                mcp_commands::mcp_install_from_marketplace,
                mcp_commands::mcp_upsert_local_server,
                mcp_commands::mcp_set_server_enabled,
                mcp_commands::mcp_set_server_apps,
                mcp_commands::mcp_remove_server,
                notification::send_notification,
                file_io::save_binary_file,
                file_io::save_text_file,
                file_io::open_local_path,
                remote_image_commands::fetch_remote_image,
                chat_image_commands::preview::read_chat_image_preview,
                display_asset_commands::read_display_asset,
                browser_commands::browser_get_state,
                browser_commands::browser_set_visibility,
                browser_commands::browser_refresh_capability,
                browser_commands::browser_start_runtime,
                browser_commands::browser_stop_runtime,
                browser_commands::browser_create_tab,
                browser_commands::browser_get_engine_settings,
                browser_commands::browser_set_full_engine,
                browser_commands::browser_install_full_engine,
                browser_commands::browser_native_view,
                browser_commands::browser_native_action,
                browser_commands::browser_ensure_initial_tab,
                browser_commands::browser_close_tab,
                browser_commands::browser_navigate_tab,
                browser_commands::browser_back,
                browser_commands::browser_forward,
                browser_commands::browser_reload_tab,
                browser_commands::browser_capture_screenshot,
                browser_commands::browser_inspect_element,
                browser_commands::browser_resize_viewport,
                browser_commands::browser_subscribe_frames,
                browser_commands::browser_ack_frame,
                browser_commands::browser_get_frame_subscription,
                browser_commands::browser_send_input,
                browser_commands::browser_unsubscribe_frames,
                browser_commands::browser_register_host,
                browser_commands::browser_create_window,
                browser_commands::browser_close_window,
                browser_commands::browser_close_window_preserving_tabs,
                browser_commands::browser_focus_window,
                browser_commands::browser_complete_window_open,
                browser_commands::browser_complete_window_close,
                browser_commands::browser_heartbeat_host,
                browser_commands::browser_unregister_host,
                browser_commands::browser_set_host_visible,
                browser_commands::browser_activate_tab,
                browser_commands::browser_begin_view_claim,
                browser_commands::browser_subscribe_claim_frames,
                browser_commands::browser_ack_claim_frame,
                browser_commands::browser_commit_view_claim,
                browser_commands::browser_abort_view_claim,
                browser_commands::browser_set_user_held,
                browser_commands::browser_answer_dialog,
                browser_commands::browser_choose_files,
                browser_commands::browser_cancel_download,
                browser_commands::browser_open_download,
                browser_commands::browser_reveal_download,
                crate::native_page::native_page_command,
                backup::backup_create,
                backup::backup_inspect,
                backup::backup_scan_external_conflicts,
                backup::backup_restore_stage,
                backup::backup_cancel,
                chat_channel_commands::list_chat_channels,
                chat_channel_commands::create_chat_channel,
                chat_channel_commands::update_chat_channel,
                chat_channel_commands::delete_chat_channel,
                chat_channel_commands::save_chat_channel_token,
                chat_channel_commands::get_chat_channel_has_token,
                chat_channel_commands::delete_chat_channel_token,
                chat_channel_commands::connect_chat_channel,
                chat_channel_commands::disconnect_chat_channel,
                chat_channel_commands::test_chat_channel,
                chat_channel_commands::get_chat_channel_status,
                chat_channel_commands::get_chat_channel_readiness,
                chat_channel_commands::quick_check_chat_channel,
                chat_channel_commands::full_loop_chat_channel,
                chat_channel_commands::list_chat_channel_messages,
                crate::commands::chat_channel_runtime::list_chat_channel_conversations,
                crate::commands::chat_channel_runtime::get_chat_channel_conversation_runtime,
                chat_channel_commands::get_chat_command_prefix,
                chat_channel_commands::set_chat_command_prefix,
                chat_channel_commands::get_chat_event_filter,
                chat_channel_commands::set_chat_event_filter,
                chat_channel_commands::get_chat_event_webhooks,
                chat_channel_commands::set_chat_event_webhooks,
                chat_channel_commands::get_chat_message_language,
                chat_channel_commands::set_chat_message_language,
                chat_channel_commands::get_chat_natural_router_config,
                chat_channel_commands::set_chat_natural_router_config,
                chat_channel_commands::save_chat_natural_router_api_key,
                chat_channel_commands::delete_chat_natural_router_api_key,
                chat_channel_commands::start_chat_channel_qr,
                chat_channel_commands::poll_chat_channel_qr,
                chat_channel_commands::cancel_chat_channel_qr,
                chat_channel_commands::weixin_get_qrcode,
                chat_channel_commands::weixin_check_qrcode,
                chat_channel_commands::wecom_get_auth_status,
                chat_channel_commands::wecom_start_auth,
                model_provider_commands::list_model_providers,
                model_provider_commands::create_model_provider,
                model_provider_commands::update_model_provider,
                model_provider_commands::delete_model_provider,
                web::start_web_server,
                web::stop_web_server,
                web::get_web_server_status,
                web::get_web_service_config,
                web::update_web_service_config,
                web::probe_web_service_port,
            ])
            .build(crate::brand::configure(tauri::generate_context!()));
        let app = match app {
            Ok(app) => {
                build_stage.complete();
                app
            }
            Err(error) => {
                build_stage.fail(&error);
                panic!("error while building tauri application: {error}");
            }
        };
        #[cfg(all(target_os = "windows", not(debug_assertions)))]
        drop(startup_gate);
        crate::logging::emergency::write_event("event_loop", "begin", "runtime", None);
        app.run(|app, event| match event {
            tauri::RunEvent::Exit => {
                // 系统结束会话时 Tao 会直接退出，同步记录避免异步日志来不及落盘。
                crate::logging::emergency::write_event("event_loop_exit", "ok", "shutdown", None);
            }
            tauri::RunEvent::ExitRequested { api, code, .. } => {
                if code == Some(tauri::RESTART_EXIT_CODE) {
                    crate::desktop_shutdown::shutdown_blocking(
                        app,
                        crate::desktop_shutdown::ShutdownReason::WindowsUpdate,
                    );
                } else if !crate::desktop_shutdown::is_shutdown_complete() {
                    crate::logging::emergency::write_event(
                        "exit_requested",
                        "begin",
                        "shutdown",
                        None,
                    );
                    api.prevent_exit();
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.hide();
                    }
                    crate::desktop_shutdown::start_async_shutdown(
                        app,
                        crate::desktop_shutdown::ShutdownReason::NormalExit,
                    );
                }
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => {
                // Dock-icon click: bring the workspace forward
                // unconditionally. `has_visible_windows` is true
                // whenever any aux window (settings, commit…)
                // is alive, so gating on it would suppress recovery
                // even though `main` itself is hidden.
                // `show_main_window` is idempotent — already-visible
                // windows just get re-focused, which is what dock
                // activation should do anyway.
                windows::show_main_window(app);
            }
            _ => {}
        });
        crate::logging::emergency::write_event("process_exit", "ok", "shutdown", None);
    }
}

#[cfg(feature = "tauri-runtime")]
pub use tauri_app::run;
