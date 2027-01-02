//! 主进程模型出口按会话解析模型并准备媒体，计费与上游候选选择由 Fusion 完成。
use super::manager::ConnectionManager;
use std::{
    io,
    net::Ipv4Addr,
    sync::{Arc, OnceLock, RwLock},
};

use axum::{routing::any, Router};
use rand::{rngs::OsRng, RngCore};
use tokio::{
    sync::{Mutex, Semaphore},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

mod assets;
mod auth;
pub(crate) mod binding;
mod budget;
mod diagnostics;
mod edit;
mod error;
mod error_response;
mod file_fallback;
mod file_fallback_body;
mod file_fallback_store;
mod file_input;
pub(crate) mod file_upload;
mod forward;
mod headers;
mod image_fallback;
pub(crate) mod internal_chat;
mod json_image;
mod json_scan;
mod json_string;
mod limits;
mod media;
mod media_string;
mod model_body;
pub(crate) mod model_channels;
mod reference_access;
mod retry;
mod retry_progress;
mod rewrite;
pub(crate) mod route_groups;
pub(crate) mod route_selection;
pub(crate) mod routing;
mod session_image;
mod spool;
mod spool_budget;
mod target;
mod token_count;
mod transport;
mod websocket;
mod work;

pub(crate) use auth::scope as account_scope;
pub(crate) use auth::update_credentials;
pub(crate) use auth::AccountScope;
pub(crate) use edit::upload_edit_body;
pub(crate) use token_count::catalog_refreshed;

struct ActiveGateway {
    base: String,
    runtime: std::sync::Weak<Runtime>,
}

static ACTIVE_BASE: OnceLock<RwLock<Option<ActiveGateway>>> = OnceLock::new();

fn active_base() -> &'static RwLock<Option<ActiveGateway>> {
    ACTIVE_BASE.get_or_init(|| RwLock::new(None))
}

pub(crate) fn base_url(anthropic: bool) -> Option<String> {
    active_base()
        .read()
        .ok()?
        .as_ref()
        .map(|active| target::model_base(&active.base, anthropic))
}

pub(crate) fn endpoint(path: &str) -> Option<String> {
    active_base()
        .read()
        .ok()?
        .as_ref()
        .map(|active| format!("{}/v1/{}", active.base, path.trim_start_matches('/')))
}

pub(crate) struct ModelGateway {
    shutdown: CancellationToken,
    task: Mutex<Option<JoinHandle<()>>>,
    base: String,
}

pub(super) struct Runtime {
    connections: ConnectionManager,
    client: reqwest::Client,
    upstream: String,
    authority: String,
    prefix: String,
    requests: Arc<Semaphore>,
    images: Arc<Semaphore>,
    work: Arc<Semaphore>,
    sockets: Arc<Semaphore>,
    cache: assets::AssetCache,
    token_counts: token_count::CountCache,
    asset_locks: Vec<tokio::sync::Mutex<()>>,
    shutdown: CancellationToken,
}

impl ModelGateway {
    pub async fn start(connections: ConnectionManager) -> io::Result<Self> {
        let tcp = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        crate::web::socket_inherit::mark_listener_non_inheritable(&tcp)?;
        let authority = tcp.local_addr()?.to_string();
        let mut secret = [0_u8; 32];
        OsRng
            .try_fill_bytes(&mut secret)
            .map_err(io::Error::other)?;
        let prefix = format!(
            "/{}",
            secret
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        let shutdown = CancellationToken::new();
        let runtime = Arc::new(Runtime::new(
            (authority.clone(), prefix.clone()),
            shutdown.clone(),
            connections,
        )?);
        let base = format!("http://{authority}{prefix}");
        *active_base()
            .write()
            .map_err(|_| io::Error::other("Local gateway state unavailable"))? =
            Some(ActiveGateway {
                base: base.clone(),
                runtime: Arc::downgrade(&runtime),
            });
        diagnostics::ready(&runtime);
        let task = tokio::spawn(serve(tcp, runtime));
        Ok(Self {
            shutdown,
            task: Mutex::new(Some(task)),
            base,
        })
    }

    pub fn stop(&self) {
        self.shutdown.cancel();
        if let Ok(mut active) = active_base().write() {
            if active
                .as_ref()
                .is_some_and(|gateway| gateway.base == self.base)
            {
                *active = None;
            }
        }
    }

    pub async fn shutdown(&self, deadline: tokio::time::Instant) -> bool {
        self.stop();
        let mut task = self.task.lock().await;
        let Some(mut join) = task.take() else {
            return true;
        };
        match tokio::time::timeout_at(deadline, &mut join).await {
            Ok(result) => result.is_ok(),
            Err(_) => {
                join.abort();
                let _ = join.await;
                tracing::warn!(target: "model_gateway", "local model shutdown deadline exceeded");
                false
            }
        }
    }
}

impl Drop for ModelGateway {
    fn drop(&mut self) {
        self.stop();
        if let Some(task) = self.task.get_mut().take() {
            task.abort();
        }
    }
}

impl Runtime {
    fn new(
        (authority, prefix): (String, String),
        shutdown: CancellationToken,
        connections: ConnectionManager,
    ) -> io::Result<Self> {
        let client = reqwest::Client::builder()
            // 模型出口固定直连，避免继承系统或环境变量中的失效代理。
            .no_proxy()
            .connect_timeout(limits::CONNECT_TIMEOUT)
            .read_timeout(limits::HEADER_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .pool_max_idle_per_host(limits::IDLE_CONNECTIONS)
            .build()
            .map_err(io::Error::other)?;
        Ok(Self {
            connections,
            upstream: crate::acp::provider_overlay::cloud_model_gateway_base_url(),
            client,
            authority,
            prefix,
            shutdown,
            requests: Arc::new(Semaphore::new(limits::MAX_REQUESTS)),
            images: Arc::new(Semaphore::new(limits::MAX_IMAGE_WORK)),
            work: Arc::new(Semaphore::new(limits::MAX_BLOCKING_WORK)),
            sockets: Arc::new(Semaphore::new(limits::MAX_WEBSOCKETS)),
            cache: assets::AssetCache::default(),
            token_counts: token_count::CountCache::default(),
            asset_locks: (0..limits::MAX_ASSET_LOCKS)
                .map(|_| tokio::sync::Mutex::new(()))
                .collect(),
        })
    }
}

async fn serve(tcp: tokio::net::TcpListener, runtime: Arc<Runtime>) {
    use futures_util::FutureExt;
    let stop = runtime.shutdown.clone();
    let router = Router::new()
        .fallback(any(forward::handle))
        .with_state(runtime);
    let listener = axum::serve(tcp, router).with_graceful_shutdown(stop.clone().cancelled_owned());
    let result = std::panic::AssertUnwindSafe(async move { listener.await })
        .catch_unwind()
        .await;
    if !matches!(result, Ok(Ok(()))) {
        tracing::error!(target: "model_gateway", "local model listener failed; restart required");
    }
    // 异常退出不回退云端大包；保留地址使请求明确失败，重启主进程服务后重建。
    stop.cancel();
}
