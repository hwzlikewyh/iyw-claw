#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod account;
mod account_data;
mod account_puzzle;
mod account_sidebar;
mod activity_border;
mod agent_glyph;
mod appearance;
mod appearance_palette;
mod artifact_dialog;
mod attachment;
mod fusion_file;
mod fusion_error;
mod attachment_badge;
mod auxiliary_resize;
mod automation_page;
mod browser_panel;
mod builtin_tool;
mod chat_failure;
mod request_error;
mod request_retry;
mod request_diagnostics;
mod reply_artifacts;
mod resource_page;
mod chrome;
mod brand_icon;
mod conversation_share;
mod chrome_status;
mod title_popover;
mod network_panel;
mod chrome_workspace_switch;
mod compact_selectors;
mod composer_content;
mod composer_activity;
mod composer_field;
mod composer_plugin;
mod composer_source_menu;
mod composer_sources;
mod composer_toolbar;
mod composer_panel;
mod composer_task;
mod composer_task_rail;
mod composer_delivery;
mod composer_share;
mod composer_intelligent_ui;
mod conversation_layout;
mod composer_agent;
mod conversation_tools;
mod dialog_controls;
#[cfg(target_os="windows")]
mod desktop_brand;
mod directory_browser;
mod display_preferences;
mod home;
mod knowledge_composer;
mod knowledge_data;
mod knowledge_picker;
mod live_event_state;
mod live_markdown;
mod live_reply;
mod message_entrance;
mod message_image;
mod message_list;
mod message_links;
mod message_nav;
mod model_picker;
mod model_picker_format;
mod motion;
mod page_motion;
mod native_assets;
mod native_qr;
mod native_language;
mod task_notifications;
mod native_text_preview;
#[cfg(target_os="windows")]
mod native_pdf;
mod native_dialog;
mod preview;
mod process_data;
mod process_fold;
mod process_surface;
mod project_dialog;
mod project_menu;
mod project_reference;
mod quick_message_menu;
mod relative_time;
mod running_badge;
mod scenario_card;
mod scenario_content;
mod scenario_images;
mod scenario_package;
mod scenario_variable;
mod search;
mod selector_compat;
mod selector_data;
mod selector_limits;
mod selector_state;
mod selector_ui;
mod service;
mod service_start;
mod session_manager;
mod session_preparation;
mod session_recovery;
mod session_usage;
mod session_usage_view;
mod shell;
mod sidebar;
mod side_question;
mod sidebar_controls;
mod sidebar_filter;
mod sidebar_resize;
mod sidebar_sessions;
mod sidebar_session_menu;
mod session_action_window;
mod session_details;
mod sidebar_tree;
mod summary_text;
mod tool_activity;
mod tool_sources;
mod transcript;
mod user_message_actions;
mod user_message_copy;
mod history_references;
mod plugin_presentation;
mod library_page;
mod user_memory_dialog;
#[cfg(target_os = "windows")]
mod preview_worker;
#[cfg(target_os = "windows")]
mod html_document;
#[cfg(target_os = "windows")]
mod webview_corners;
#[cfg(target_os = "windows")]
mod tray;
mod turn_usage;
mod turn_completion;
mod update_dialog;
mod web_mount;
mod window_geometry;
#[cfg(windows)]
mod workspace_instance;
mod working_mark;
mod workspace;
mod workspace_attachments;
mod workspace_files;
mod workspace_pages;
mod workspace_permission;
mod workspace_selectors;
mod workspace_settings;
mod workspace_tab_bar;
mod workspace_tabs;
mod conversation_panes;
mod footer_fork;
mod workspace_turn;
mod workspace_ui;

use gpui_kit::*;
use native_assets::WorkspaceAssets;
use std::path::PathBuf;

fn main() {
    #[cfg(target_os="windows")]
    if let Err(error)=desktop_brand::initialize(){desktop_brand::startup_error(&error);return;}
    #[cfg(target_os = "windows")]
    std::env::set_var("GPUI_DISABLE_DIRECT_COMPOSITION", "true");
    #[cfg(target_os = "linux")]
    let app = gpui_kit::platform::linux(WindowingModes::X11);
    #[cfg(not(target_os = "linux"))]
    let app = gpui_kit::application();

    let argument = std::env::args_os().nth(1);
    let replay = argument.as_deref() == Some(std::ffi::OsStr::new("--replay"));
    let initial = argument.filter(|_| !replay).map(PathBuf::from);
    #[cfg(windows)]
    let workspace_instance = if !replay && initial.is_none() {
        match workspace_instance::WorkspaceInstance::acquire() {
            Ok(Some(instance)) => Some(instance),
            Ok(None) => return,
            Err(error) => { desktop_brand::startup_error(&error.to_string()); return; }
        }
    } else { None };
    app.with_assets(WorkspaceAssets).run(move |cx| {
        #[cfg(windows)]
        if let Some(instance) = workspace_instance { cx.set_global(instance); }
        gpui_kit::init(cx);
        #[cfg(windows)]
        cx.set_app_identity(desktop_brand::identifier(), desktop_brand::name());
        workspace_settings::preferences::Preferences::load(cx);
        dialog_controls::init(cx);
        workspace_tab_bar::init(cx);
        motion::sync_system_preference(cx);
        motion::configure_dialogs(cx);
        let shortcut = if cfg!(target_os = "macos") {
            "cmd-b"
        } else {
            "ctrl-b"
        };
        cx.bind_keys([KeyBinding::new(
            shortcut,
            sidebar::ToggleSidebar,
            Some("NativeWorkspace"),
        )]);
        let search_key = if cfg!(target_os = "macos") {
            "cmd-k"
        } else {
            "ctrl-k"
        };
        let settings_key = if cfg!(target_os = "macos") {
            "cmd-,"
        } else {
            "ctrl-,"
        };
        cx.bind_keys([
            KeyBinding::new(
                if cfg!(target_os = "macos") {
                    "cmd-e"
                } else {
                    "ctrl-e"
                },
                conversation_tools::ToggleAuxPanel,
                Some("NativeWorkspace"),
            ),
            KeyBinding::new(
                settings_key,
                workspace_settings::OpenSettings,
                Some("NativeWorkspace"),
            ),
            KeyBinding::new(search_key, search::ToggleSearch, Some("NativeWorkspace")),
            KeyBinding::new(search_key, search::ToggleSearch, Some("NativeSearch")),
        ]);
        workspace_settings::shortcuts::install(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        if !replay && initial.is_none() {
            window_geometry::open(
                window_geometry::options(
                    None,
                    (size(px(1260.), px(860.)), size(px(400.), px(600.))),
                    cx,
                ),
                cx,
                |window, cx| {
                    #[cfg(target_os="windows")]
                    window.set_window_title(&format!("{} · 原生工作台",desktop_brand::name()));
                    #[cfg(windows)]
                    workspace_instance::WorkspaceInstance::window_ready(window, cx);
                    #[cfg(not(target_os="windows"))]
                    window.set_window_title("原助理 · 原生工作台");
                    cx.new(|cx| workspace::Workspace::new(window, cx))
                },
                |result, cx| window_started(result.map(|(w, view)| (w, Some(view.downgrade()))), cx),
            );
        } else {
            window_geometry::open(WindowOptions::default(), cx, move |window, cx| {
                window.set_window_title("原助理 · GPUI");
                cx.new(|cx| {
                    let mut shell = shell::Shell::open(window, cx);
                    if replay {
                        shell.replay(cx);
                    }
                    if let Some(path) = initial {
                        shell.load(path, window, cx);
                    }
                    shell
                })
            }, |result, cx| window_started(result.map(|(w, _)| (w, None)), cx));
        }
    });
}

fn window_started(result: Result<(AnyWindowHandle, Option<WeakEntity<workspace::Workspace>>), String>, cx: &mut App) {
        match result {
            Ok((_window, _workspace)) =>
            {
                #[cfg(target_os = "windows")]
                if let Err(error) = tray::install((_window,_workspace), cx) {
                    eprintln!("系统托盘创建失败：{error}");
                }
            }
            Err(error) => {
                eprintln!("原生窗口启动失败：{error}");
                cx.quit();
            }
        }
}
