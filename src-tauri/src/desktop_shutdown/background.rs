use std::sync::atomic::Ordering;
use std::time::Instant;

use futures_util::FutureExt;

use super::{shutdown_resources, ShutdownReason, QUITTING, SHUTDOWN_COMPLETE, SHUTDOWN_STARTED};

fn claim_cleanup() -> bool {
    QUITTING.store(true, Ordering::Release);
    !SHUTDOWN_COMPLETE.load(Ordering::Acquire) && !SHUTDOWN_STARTED.swap(true, Ordering::AcqRel)
}

async fn cleanup(app: &tauri::AppHandle, reason: ShutdownReason) {
    let started = Instant::now();
    tracing::info!(
        shutdown_reason = reason.as_str(),
        background = true,
        "[shutdown] started"
    );
    let complete = match std::panic::AssertUnwindSafe(shutdown_resources(app, reason))
        .catch_unwind()
        .await
    {
        Ok(complete) => complete,
        Err(_) => {
            tracing::error!(
                shutdown_reason = reason.as_str(),
                "[shutdown] background cleanup panicked"
            );
            false
        }
    };
    tracing::info!(
        shutdown_reason = reason.as_str(),
        elapsed_ms = started.elapsed().as_millis() as u64,
        complete,
        background = true,
        "[shutdown] finished"
    );
    // 清理任务已结束，即使单个资源清理失败也允许最终退出。
    SHUTDOWN_COMPLETE.store(true, Ordering::Release);
}

pub(crate) fn start_async_shutdown(app: &tauri::AppHandle, reason: ShutdownReason) {
    if claim_cleanup() {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            cleanup(&app, reason).await;
            app.exit(0);
        });
    }
}

pub(crate) async fn restart(app: &tauri::AppHandle) -> ! {
    if claim_cleanup() {
        // 原生 WebView 的清理需要主线程响应，必须先完成，再发送 Tauri 重启事件。
        cleanup(app, ShutdownReason::Restart).await;
        app.request_restart();
    }
    // 保持调用方的任务互斥直到进程退出，同时让出 Tokio 工作线程。
    std::future::pending().await
}
