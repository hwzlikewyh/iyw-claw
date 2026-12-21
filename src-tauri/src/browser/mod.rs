#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_browser;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_browser_input;
#[cfg(all(test, feature = "tauri-runtime"))]
mod agent_browser_tests;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_timeout;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_tool_actions;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_tool_cancellation;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_tool_capture;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_tool_command;
#[cfg(not(any(feature = "tauri-runtime", feature = "server-runtime")))]
mod agent_tool_stub;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_tool_support;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_tools;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_turn_leases;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod agent_window;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod cdp_errors;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod cdp_events;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod cdp_maps;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod cdp_observer;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod cdp_popups;
mod cdp_records;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod command_bootstrap;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod command_diagnostics;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod command_output;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod command_runner;
mod control;
mod control_lease;
mod control_waiter;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod engine;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod engine_prefetch;
#[cfg(feature = "tauri-runtime")]
mod engine_settings;
mod error;
#[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
pub mod gpui_host;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod fingerprint;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod frame_protocol;
#[cfg(feature = "tauri-runtime")]
mod iyw_login;
mod manager;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod manager_cdp;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod manager_idle;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod manager_recovery;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod manager_runtime;
#[cfg(feature = "tauri-runtime")]
mod native;
#[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
#[path = "gpui_native.rs"]
mod native;
#[cfg(feature = "tauri-runtime")]
mod obscura;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod process;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod profile;
mod records;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod resource_gate;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod runtime;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod runtime_launch;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod screenshot_quota;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod sidecar;
mod state;
mod state_cdp;
mod state_hosts;
mod state_recovery;
mod state_runtime;
mod state_tabs;
mod state_views;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod stream;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod stream_input;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod stream_lifecycle;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod stream_manager;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod stream_task;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod tab_actions;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod tab_binding;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod tab_cleanup;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod tab_cleanup_registry;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod tab_launch;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod tab_metadata;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod tab_recovery;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod tabs;
mod types;
mod types_cdp;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod user_action;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod user_action_completion;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod user_capture;
mod user_control_lease;
#[cfg(feature = "tauri-runtime")]
mod view_host_lifecycle;
#[cfg(feature = "tauri-runtime")]
mod views;
#[cfg(all(any(feature = "tauri-runtime", feature = "server-runtime"), target_os = "windows"))]
mod windows_process;
#[cfg(all(any(feature = "tauri-runtime", feature = "server-runtime"), target_os = "windows"))]
mod windows_process_values;

pub use control_lease::AgentControlLease;
pub use error::{BrowserError, BrowserErrorCode, BrowserErrorContext};
pub use manager::BrowserSessionManager;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod visibility;
#[cfg(feature = "tauri-runtime")]
pub use engine_settings::BrowserEngineSettings;
#[cfg(feature = "tauri-runtime")]
pub(crate) use runtime::ManagedBrowserProcessSnapshot;
#[cfg(feature = "tauri-runtime")]
pub use stream_input::*;
pub use types::*;
pub use types_cdp::*;
#[cfg(feature = "tauri-runtime")]
pub use visibility::BrowserVisibilityUpdate;

pub(crate) fn agent_runtime_available() -> bool {
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        return false;
    }
    #[cfg(all(feature = "server-runtime", not(feature = "tauri-runtime")))]
    {
        return gpui_host::available();
    }
    #[cfg(any(feature = "tauri-runtime", not(feature = "server-runtime")))]
    cfg!(feature = "tauri-runtime")
}

pub const BROWSER_AGENT_TOOL_NAMES: &[&str] = &[
    "browser",
    "browser_list_tabs",
    "browser_open",
    "browser_read",
    "browser_snapshot",
    "browser_click",
    "browser_fill",
    "browser_press",
    "browser_scroll",
    "browser_wait",
    "browser_screenshot",
    "browser_close_tab",
    "browser_request_user_action",
    "browser_present",
    "browser_close_window",
    "browser_command",
];

pub const MAX_DETACHED_BROWSER_WINDOWS: usize = 8;
