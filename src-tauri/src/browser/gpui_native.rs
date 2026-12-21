//! 使用 GPUI 工作台的 WebView 执行同一套轻量浏览器指令。
#[path = "native/agent.rs"]
mod agent;
#[path = "native/full_cookies.rs"]
mod full_cookies;
#[path = "gpui_native_navigation.rs"]
mod navigation;
#[path = "native/request.rs"]
mod request;
#[path = "gpui_site_data.rs"]
mod site_data;

use super::{BrowserError, BrowserErrorCode, BrowserSessionManager};
use axum::{
    extract::{
        ws::{Message, WebSocket},
        Extension, WebSocketUpgrade,
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
pub(in crate::browser) use request::NativeExecution;
use request::NativeRequest;
use serde_json::{json, Value};
use std::{sync::Arc, time::Duration};
use tokio::sync::{mpsc, oneshot, Mutex};

const MAX_REPLY: usize = 36 * 1024 * 1024;
const QUEUE_SIZE: usize = 16;
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(35);

#[derive(Default)]
pub(super) struct NativeBrowser {
    cookie_transfer: Mutex<Option<(super::BrowserEngineKind, Vec<Value>)>>,
    pub(super) full_error: Mutex<Option<String>>,
    connection: Mutex<Option<mpsc::Sender<Job>>>,
    screenshot_lock: Mutex<()>,
}

impl std::fmt::Debug for NativeBrowser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeBrowser").finish_non_exhaustive()
    }
}

struct Job {
    command: Value,
    reply: oneshot::Sender<Result<Value, BrowserError>>,
}

impl NativeBrowser {
    async fn request(&self, request: NativeRequest<'_>) -> Result<Value, BrowserError> {
        let sender = self
            .connection
            .lock()
            .await
            .clone()
            .ok_or_else(unavailable)?;
        let (reply, receive) = oneshot::channel();
        let command = json!({"tab":request.id, "op":request.action,"args":request.values});
        let operation = async {
            sender
                .send(Job { command, reply })
                .await
                .map_err(|_| unavailable())?;
            receive.await.map_err(|_| unavailable())?
        };
        tokio::select! {
            _ = request.cancellation.cancelled() => Err(BrowserError::new(
                BrowserErrorCode::BrowserCancelled, "已取消网页操作").effect_may_have_occurred(true)),
            result = tokio::time::timeout(request.timeout, operation) => result.map_err(|_|
                BrowserError::new(BrowserErrorCode::BrowserOperationTimeout, "轻量浏览器未及时响应")
                    .effect_may_have_occurred(true))?,
        }
    }

    pub(super) async fn command(
        &self,
        id: &str,
        action: &str,
        values: Value,
    ) -> Result<Value, BrowserError> {
        let mut result = self.request(NativeRequest::new(id, action, values)).await?;
        if action == "capture" && result["data"].is_string() {
            result["mimeType"] = json!("image/png");
        }
        Ok(result)
    }

    pub(super) async fn refresh(&self) -> Result<Value, BrowserError> {
        self.request(NativeRequest::new("", "refresh", Value::Null))
            .await
    }
}

pub(super) async fn connect(
    ws: WebSocketUpgrade,
    Extension(manager): Extension<BrowserSessionManager>,
    headers: HeaderMap,
) -> Response {
    if headers.contains_key("origin") || !headers.contains_key("authorization") {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.max_message_size(MAX_REPLY)
        .on_upgrade(move |socket| serve(socket, manager.native))
}

async fn serve(mut socket: WebSocket, native: Arc<NativeBrowser>) {
    let (sender, mut receiver) = mpsc::channel(QUEUE_SIZE);
    {
        let mut current = native.connection.lock().await;
        if current.as_ref().is_some_and(|s| !s.is_closed()) {
            return;
        }
        *current = Some(sender);
    }
    loop {
        let job = tokio::select! {
            message = socket.recv() => match message {
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                _ => break,
            },
            job = receiver.recv() => match job {
                Some(job) if job.reply.is_closed() => continue,
                Some(job) => job,
                None => break,
            },
        };
        let result =
            tokio::time::timeout(RESPONSE_TIMEOUT, exchange(&mut socket, job.command)).await;
        match result {
            Ok(Some(value)) => {
                let _ = job.reply.send(value);
            }
            _ => break,
        }
    }
    native.cookie_transfer.lock().await.take();
}

async fn exchange(
    socket: &mut WebSocket,
    mut action: Value,
) -> Option<Result<Value, BrowserError>> {
    let id = uuid::Uuid::new_v4().to_string();
    action["request"] = json!(id);
    socket
        .send(Message::Text(action.to_string().into()))
        .await
        .ok()?;
    let Message::Text(text) = socket.recv().await?.ok()? else {
        return None;
    };
    let mut response: Value = serde_json::from_str(&text).ok()?;
    if response["request"] != id {
        return None;
    }
    if let Some(message) = response["error"].as_str() {
        return Some(Err(native_error(message.chars().take(240).collect())));
    }
    Some(Ok(response["value"].take()))
}

fn unavailable() -> BrowserError {
    BrowserError::new(
        BrowserErrorCode::BrowserRuntimeUnavailable,
        "工作台轻量浏览器尚未连接",
    )
}

fn native_error(message: String) -> BrowserError {
    let code = if message.contains("STALE_REF") {
        BrowserErrorCode::BrowserSnapshotStale
    } else {
        BrowserErrorCode::BrowserInvalidArgument
    };
    BrowserError::new(code, message)
}
