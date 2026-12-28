use super::{AppState, Arc, ExitCode};
use std::sync::mpsc;
use tokio::runtime::{Handle, Runtime};
use tokio::sync::oneshot;

/// 只从本机应用启动入口传给 UI，所有窗口使用同一个业务运行时。
pub struct Desktop {
    pub state: Arc<AppState>,
    pub runtime: Handle,
    pub router: axum::Router,
    pub port: u16,
    pub token: Arc<str>,
}

pub type OpenDesktop = Box<dyn FnOnce(Desktop)>;

pub(super) struct Startup {
    ready: mpsc::SyncSender<Desktop>,
    closed: oneshot::Receiver<()>,
}

impl Startup {
    pub(super) fn ready(
        self,
        state: &Arc<AppState>,
        router: &axum::Router,
        (port, token): (u16, String),
    ) -> oneshot::Receiver<()> {
        let _ = self.ready.send(Desktop {
            state: state.clone(),
            runtime: Handle::current(),
            router: router.clone(),
            port,
            token: token.into(),
        });
        self.closed
    }
}

pub(super) fn configure_workers(builder: &mut tokio::runtime::Builder) {
    // GPUI 已有独立后台执行器，同进程的业务 I/O 无需再按全部逻辑核数常驻线程。
    const MAX_WORKERS: usize = 4;
    if std::env::var_os("TOKIO_WORKER_THREADS").is_none() {
        if let Ok(available) = std::thread::available_parallelism() {
            builder.worker_threads(available.get().min(MAX_WORKERS));
        }
    }
}

pub(super) fn serve(runtime: Runtime, open: OpenDesktop) -> ExitCode {
    let (ready, desktop) = mpsc::sync_channel(1);
    let (close, closed) = oneshot::channel();
    // UI 始终在主线程，业务在 Tokio 工作线程。启动失败也会丢弃发送端，唤醒等待者。
    let server = runtime.spawn(super::async_main(Some(Startup { ready, closed })));
    if let Ok(desktop) = desktop.recv() {
        tracing::info!(port = desktop.port, "[desktop] local runtime ready");
        open(desktop);
        tracing::info!("[desktop] event loop exited, draining services");
    }
    let _ = close.send(());
    match runtime.block_on(server) {
        Ok(exit) => exit,
        Err(error) => {
            tracing::error!(panic = error.is_panic(), "[desktop] service task stopped");
            ExitCode::FAILURE
        }
    }
}
