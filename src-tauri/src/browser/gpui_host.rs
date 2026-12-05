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
use serde::Deserialize;
use serde_json::{json, Value};

/// 仅在 GPUI 启动器指定的回环监听器上装载，沿用外层 API 身份校验。
pub(crate) fn routes() -> Router {
    if std::env::var("IYW_GPUI_BROWSER_HOST").as_deref() != Ok("1")
        || std::env::var("IYW_CLAW_HOST").as_deref() != Ok("127.0.0.1")
    {
        return Router::new();
    }
    let capability = BrowserCapability {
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
    };
    Router::new()
        .route("/browser_workspace_host", get(connect))
        .layer(Extension(BrowserSessionManager::new(capability)))
}
async fn connect(
    ws: WebSocketUpgrade,
    Extension(manager): Extension<BrowserSessionManager>,
) -> Response {
    ws.max_message_size(32 * 1024)
        .on_upgrade(move |socket| serve(socket, manager))
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Request {
    Create,
    Activate {
        tab: String,
    },
    Close {
        tab: String,
    },
    Page {
        tab: String,
        url: String,
        title: String,
    },
    Visible {
        visible: bool,
    },
}

struct Host {
    id: String,
    manager: BrowserSessionManager,
}
impl Host {
    async fn open(manager: BrowserSessionManager) -> Result<Self, String> {
        let mut state = manager.state.write().await;
        if let RuntimeStartDecision::Start(ticket) =
            state.begin_runtime_start().map_err(|e| e.message)?
        {
            state
                .complete_runtime_start(&ticket)
                .map_err(|e| e.message)?;
        }
        let label = format!("gpui-{}", uuid::Uuid::new_v4());
        let (id, _, _) = state
            .register_host(label, BrowserHostKind::Docked)
            .map_err(|e| e.message)?;
        drop(state);
        Ok(Self {
            id,
            manager,
        })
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
    async fn apply(&self, request: Request) -> Result<(), String> {
        match request {
            Request::Create => {
                let url = "about:blank".to_owned();
                let ticket = self
                    .manager
                    .reserve_tab(url.clone(), Some(self.id.clone()))
                    .await
                    .map_err(|e| e.message)?;
                if let Err(e) = self
                    .manager
                    .commit_tab_live(&ticket, ticket.tab_id.clone(), String::new(), url)
                    .await
                {
                    let _ = self.manager.rollback_tab(&ticket).await;
                    return Err(e.message);
                }
                self.activate(&ticket.tab_id).await
            }
            Request::Visible { visible } => self.set_visible(visible).await,
            Request::Activate { tab } => self.activate(&tab).await,
            Request::Close { tab } if self.owns(&tab).await => self.close_tab(&tab).await,
            Request::Page { tab, url, title } if self.owns(&tab).await => {
                if url != "about:blank"
                    && !reqwest::Url::parse(&url)
                        .is_ok_and(|u| matches!(u.scheme(), "https" | "http"))
                {
                    return Err("网址无效".into());
                }
                let mut state = self.manager.state.write().await;
                let ticket = state.begin_tab_navigation(&tab).map_err(|e| e.message)?;
                state
                    .finish_tab_navigation(&ticket, title.chars().take(512).collect(), url)
                    .map_err(|e| e.message)
            }
            _ => Err("标签已关闭".into()),
        }
    }
    async fn activate(&self, id: &str) -> Result<(), String> {
        let mut state = self.manager.state.write().await;
        // 新建／关闭标签会增加宿主代次，不能继续使用连接注册时的快照。
        let generation = state.hosts.get(&self.id)
            .ok_or("浏览器宿主已关闭，请重新打开浏览器")?.generation;
        state.activate_host_tab(&self.id, generation, id)
            .map(|_| ())
            .map_err(|e| e.message)
    }
    async fn set_visible(&self, visible: bool) -> Result<(), String> {
        let mut state = self.manager.state.write().await;
        let generation = state.hosts.get(&self.id)
            .ok_or("浏览器宿主已关闭，请重新打开浏览器")?.generation;
        state.heartbeat_host(&self.id, generation, visible)
            .map(|_| ())
            .map_err(|e| e.message)
    }
    async fn close_tab(&self, id: &str) -> Result<(), String> {
        let ticket = self
            .manager
            .begin_tab_close(id)
            .await
            .map_err(|e| e.message)?;
        self.manager
            .finish_tab_close(&ticket)
            .await
            .map_err(|e| e.message)
    }
    async fn snapshot(&self) -> Value {
        let state = self.manager.state.read().await;
        let host = &state.hosts[&self.id];
        let tabs: Vec<_> = host
            .tab_order
            .iter()
            .filter_map(|id| state.tabs.get(id))
            .map(|t| json!({"id":t.id,"url":t.url,"title":t.title}))
            .collect();
        json!({"tabs":tabs,"active":host.active_tab_id})
    }
    async fn release(self) {
        let tabs = self.manager.state.read().await.host_tab_ids(&self.id);
        for id in tabs {
            let _ = self.close_tab(&id).await;
        }
        self.manager.state.write().await.unregister_host(&self.id);
    }
}

async fn serve(mut socket: WebSocket, manager: BrowserSessionManager) {
    let host = match Host::open(manager).await {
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
        let result = match serde_json::from_str::<Request>(&text) {
            Ok(request) => host.apply(request).await,
            Err(_) => Err("无法读取浏览器请求".into()),
        };
        let mut snapshot = host.snapshot().await;
        if let Err(error) = result {
            snapshot["error"] = Value::from(error);
        }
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
