#[path = "gpui_engine.rs"]
mod engine;
#[path = "gpui_frames.rs"]
mod frames;
#[path = "gpui_page_actions.rs"]
mod page_actions;
#[path = "gpui_tabs.rs"]
mod tabs;
#[path = "gpui_transfer.rs"]
mod transfer;
#[path = "gpui_target.rs"]
mod target;

use super::{
    records::RuntimeStartDecision, BrowserCapability, BrowserEngineKind, BrowserEngineSummary,
    BrowserHostKind, BrowserRuntimeStatus, BrowserSessionManager,
};
use axum::{
    extract::{
        ws::{Message, WebSocket},
        Extension, WebSocketUpgrade,
    },
    response::Response,
    routing::get,
    Router,
};
#[path = "gpui_requests.rs"]
mod requests;
use requests::Request;
use serde_json::{json, Value};

/// 仅在 GPUI 启动器指定的回环监听器上装载，沿用外层 API 身份校验。
pub(super) fn available() -> bool {
    std::env::var("IYW_GPUI_BROWSER_HOST").as_deref() == Ok("1")
        && std::env::var("IYW_CLAW_HOST").as_deref() == Ok("127.0.0.1")
}

pub fn manager(state: &crate::app_state::AppState) -> Option<BrowserSessionManager> {
    if !available() {
        return None;
    }
    Some(engine::shared(state))
}

fn lightweight() -> BrowserCapability {
    BrowserCapability {
        supported: true,
        status: BrowserRuntimeStatus::Ready,
        reason: None,
        platform: std::env::consts::OS.into(),
        architecture: std::env::consts::ARCH.into(),
        sidecar_version: String::new(),
        sidecar_verified: false,
        engine: Some(BrowserEngineSummary {
            kind: BrowserEngineKind::Webview,
            version: "system".into(),
        }),
    }
}

pub(crate) fn routes(state: &crate::app_state::AppState) -> Router {
    let Some(manager) = manager(state) else {
        return Router::new();
    };
    Router::new()
        .route("/browser_workspace_host", get(connect))
        .route("/browser_workspace_native", get(super::native::connect))
        .route("/browser_workspace_frames", get(frames::connect))
        .route(
            "/browser_get_engine_settings",
            axum::routing::post(engine::settings),
        )
        .route(
            "/browser_install_full_engine",
            axum::routing::post(engine::install),
        )
        .route(
            "/browser_set_full_engine",
            axum::routing::post(engine::select),
        )
        .route(
            "/browser_set_visibility",
            axum::routing::post(engine::visibility),
        )
        .layer(Extension(manager))
}
async fn connect(
    ws: WebSocketUpgrade,
    Extension(manager): Extension<BrowserSessionManager>,
) -> Response {
    ws.max_message_size(32 * 1024)
        .on_upgrade(move |socket| serve(socket, manager))
}
#[derive(Clone)]
struct Host {
    id: String,
    manager: BrowserSessionManager,
}
impl Host {
    async fn open(manager: BrowserSessionManager) -> Result<Self, String> {
        manager
            .ensure_managed_browser_enabled()
            .map_err(|e| e.message)?;
        let mut state = manager.state.write().await;
        let label = format!("gpui-{}", uuid::Uuid::new_v4());
        let (id, _, _) = state
            .register_host(label, BrowserHostKind::Docked)
            .map_err(|e| e.message)?;
        drop(state);
        Ok(Self { id, manager })
    }
    async fn owns(&self, tab: &str) -> bool {
        self.manager
            .state
            .read()
            .await
            .hosts
            .get(&self.id)
            .is_some_and(|host| host.tab_order.iter().any(|id| id == tab))
    }
    async fn apply(&mut self, request: Request) -> Result<(), String> {
        match request {
            Request::Create => self.create().await,
            Request::Register { detached } => self.register_empty(detached).await,
            Request::Visible { visible } => self.set_visible(visible).await,
            Request::Activate { tab } => self.activate(&tab).await,
            Request::Close { tab } if self.owns(&tab).await => self.close_tab(&tab).await,
            Request::Page { tab, url, title } if self.owns(&tab).await => {
                self.record_page(&tab, url, title).await
            }
            Request::Refresh => Ok(()),
            Request::Find {
                tab,
                text,
                backwards,
            } => self.find(&tab, text, backwards).await,
            Request::Stop { tab } => self.page_action(&tab, "window.stop()".into()).await,
            Request::Dialog {
                tab,
                id,
                accept,
                text,
            } => self.answer(tab, id, (accept, text)).await,
            Request::Choose { tab, id, files } => self.choose(tab, id, files).await,
            Request::CancelDownload { id } => self.cancel_download(&id).await,
            action => self.full_command(action).await,
        }
    }
    async fn activate(&self, id: &str) -> Result<(), String> {
        let mut state = self.manager.state.write().await;
        // 新建／关闭标签会增加宿主代次，不能继续使用连接注册时的快照。
        let generation = state
            .hosts
            .get(&self.id)
            .ok_or("浏览器宿主已关闭，请重新打开浏览器")?
            .generation;
        state
            .activate_host_tab(&self.id, generation, id)
            .map(|_| ())
            .map_err(|e| e.message)
    }
    async fn set_visible(&self, visible: bool) -> Result<(), String> {
        let mut state = self.manager.state.write().await;
        if !state.hosts.contains_key(&self.id) {
            return Ok(());
        }
        let generation = state
            .hosts
            .get(&self.id)
            .ok_or("浏览器宿主已关闭，请重新打开浏览器")?
            .generation;
        state
            .heartbeat_host(&self.id, generation, visible)
            .map(|_| ())
            .map_err(|e| e.message)
    }
    async fn snapshot(&self) -> Value {
        let state = self.manager.state.read().await;
        let Some(host) = state.hosts.get(&self.id) else {
            return json!({"tabs": [], "active": null, "downloads":page_actions::downloads(&state)});
        };
        let full = state
            .capability
            .engine
            .as_ref()
            .is_some_and(|e| e.kind == BrowserEngineKind::Chromix);
        let tabs: Vec<_> = host
            .tab_order
            .iter()
            .filter_map(|id| state.tabs.get(id))
            .map(|t| json!({"id":t.id,"url":t.url,"title":t.title,"generation":t.tab_generation,"pageErrors":t.page_error_count}))
            .collect();
        let prompt = host
            .active_tab_id
            .as_ref()
            .and_then(|id| page_actions::prompt(&state, id));
        let active = host.active_tab_id.clone();
        let mut result = json!({"tabs":tabs,"active":active,"full":full,"host":self.id,
            "login":state.runtime.iyw_login_status, "pageTools":true, "transfers":true,
            "downloads":page_actions::downloads(&state), "prompt":prompt});
        drop(state);
        if let Some(tab) = active {
            self.add_control_status(&tab, &mut result).await;
        }
        result
    }
    async fn release(self) {
        let tabs = self
            .manager
            .state
            .write()
            .await
            .unregister_host(&self.id)
            .tab_ids;
        let closable = self
            .manager
            .agent_turn_leases
            .mark_close_pending(&tabs)
            .await;
        for id in closable {
            if self.close_owned(&id).await.is_err() {
                tracing::warn!("GPUI tab release failed");
            }
        }
        self.manager
            .stop_browser_runtime_if_idle("gpui_disconnected")
            .await;
    }
}

async fn serve(mut socket: WebSocket, manager: BrowserSessionManager) {
    let mut host = match Host::open(manager).await {
        Ok(host) => host,
        Err(error) => {
            let _ = socket
                .send(Message::Text(json!({"error":error}).to_string().into()))
                .await;
            return;
        }
    };
    while let Some(Ok(message)) = socket.recv().await {
        let text = match message {
            Message::Text(text) => text,
            Message::Close(_) => break,
            _ => continue,
        };
        let snapshot = host.reply(&text).await;
        if socket
            .send(Message::Text(snapshot.to_string().into()))
            .await
            .is_err()
        {
            break;
        }
    }
    host.release().await;
}
