//! In-place self-update for the standalone server / Docker runtime.
//!
//! Desktop (Tauri) builds never drive this — they update through
//! `tauri-plugin-updater`. Here the running worker downloads the signed
//! release bundle for its platform, verifies it, swaps `iyw-claw-server` +
//! `web/` on disk (keeping `.bak`),
//! and then restarts:
//!
//! - **Supervised** (our `--supervise` parent, PID 1 in Docker): the worker
//!   exits with [`runtime::EXIT_RESTART`] and the supervisor relaunches it
//!   after `IYW_CLAW_RESTART_DELAY_MS`.
//! - **Standalone** (no supervisor): the worker re-execs itself.

#[cfg(feature = "tauri-runtime")]
pub mod desktop;
#[cfg(all(feature = "tauri-runtime", target_os = "linux"))]
pub(crate) mod linux_extracted;
#[cfg(feature = "tauri-runtime")]
pub mod manual;
#[cfg(feature = "tauri-runtime")]
mod manual_wait;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
pub(crate) mod task_recovery;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod recovery_store;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod recovery_resume;
#[cfg(feature = "tauri-runtime")]
mod desktop_cache;
#[cfg(any(feature = "tauri-runtime", feature = "server-runtime"))]
mod download_policy;
#[cfg(feature = "tauri-runtime")]
mod download_transport;
#[cfg(feature = "tauri-runtime")]
mod range_download;
#[cfg(feature = "server-runtime")]
pub mod native;
#[cfg(all(windows, feature = "server-runtime"))]
mod native_download;
#[cfg(all(windows, any(feature = "tauri-runtime", feature = "server-runtime")))]
mod direct_payload;
#[cfg(all(feature = "tauri-runtime", target_os = "windows"))]
mod direct_handoff;
#[cfg(all(windows, any(feature = "tauri-runtime", feature = "server-runtime")))]
mod installer_protocol;
#[cfg(all(windows, feature = "server-runtime"))]
pub mod native_package;
#[cfg(all(windows, any(feature = "tauri-runtime", feature = "server-runtime")))]
mod direct_installer;
#[cfg(all(windows, any(feature = "tauri-runtime", feature = "server-runtime")))]
mod direct_trust;
pub mod digest;
pub mod install;
pub mod offer;
pub mod preferences;
pub mod promotion;
pub mod release;
pub mod release_history;
pub mod runtime;
pub mod scheduler;
#[cfg(feature = "tauri-runtime")]
pub mod silent;
#[cfg(feature = "tauri-runtime")]
pub mod silent_safety;
pub mod state;
pub mod verify;
pub mod version;

use std::time::Duration;

pub use install::{InstallOutcome, UpdatePhase};
pub use runtime::{capability, restart_delay_ms, runtime_label, UpdateCapability};
pub use state::{new_handle as new_update_state_handle, AppUpdateState, AppUpdateStateHandle};

/// Schedule a restart that fires *after* the current HTTP response has had
/// time to flush, so the frontend receives its acknowledgement before the
/// socket drops. Returns immediately.
///
/// `hold` is the `system_op_lock` guard. It is kept alive until the process
/// exits, so a concurrent perform/rollback cannot slip into the window between
/// responding and exiting only to be killed mid-operation. `restart_now` never
/// returns, so the guard dies with the process — there is no path that leaks
/// the lock and wedges future operations.
pub fn schedule_restart(hold: tokio::sync::OwnedMutexGuard<()>) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(400)).await;
        let _hold = hold;
        restart_now();
    });
}

pub fn schedule_restart_with_operation_guard<T>(
    hold: tokio::sync::OwnedMutexGuard<()>,
    operation_hold: T,
) where
    T: Send + 'static,
{
    tokio::spawn(async move {
        // Give axum a moment to write the response body to the client.
        tokio::time::sleep(Duration::from_millis(400)).await;
        let _hold = hold;
        let _operation_hold = operation_hold;
        restart_now();
    });
}

fn restart_now() -> ! {
    match runtime::capability() {
        UpdateCapability::Supervised => {
            tracing::info!("[update] exiting for supervisor relaunch");
            std::process::exit(runtime::EXIT_RESTART);
        }
        UpdateCapability::Reexec => reexec(),
    }
}

#[cfg(unix)]
fn reexec() -> ! {
    use std::os::unix::process::CommandExt;
    let exe = runtime::self_exe();
    let args: Vec<String> = std::env::args().skip(1).collect();
    tracing::info!("[update] re-exec {} {:?}", exe.display(), args);
    // `exec` only returns on failure (it replaces the process image). The
    // listening socket is marked CLOEXEC at bind time, so it closes here and
    // the new image rebinds cleanly.
    let err = std::process::Command::new(&exe).args(&args).exec();
    tracing::error!("[update] re-exec failed: {err}; exiting");
    std::process::exit(runtime::EXIT_RESTART);
}

#[cfg(windows)]
fn reexec() -> ! {
    let exe = runtime::self_exe();
    let args: Vec<String> = std::env::args().skip(1).collect();
    tracing::info!("[update] re-spawn {} {:?}", exe.display(), args);
    match std::process::Command::new(&exe).args(&args).spawn() {
        Ok(_) => std::process::exit(0),
        Err(e) => {
            tracing::error!("[update] re-spawn failed: {e}");
            std::process::exit(runtime::EXIT_RESTART);
        }
    }
}
