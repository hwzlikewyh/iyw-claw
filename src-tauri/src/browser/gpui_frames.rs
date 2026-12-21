use super::{BrowserSessionManager, Host};
use crate::browser::BrowserFrameSubscriptionSnapshot;
use axum::{
    extract::{
        ws::{Message, WebSocket},
        Extension, WebSocketUpgrade,
    },
    response::Response,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc;

const PAGE_SYNC: Duration = Duration::from_millis(750);
const OPEN_TIMEOUT: Duration = Duration::from_secs(6);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Deserialize)]
struct Open {
    host: String,
    tab: String,
}

pub(super) async fn connect(
    ws: WebSocketUpgrade,
    Extension(manager): Extension<BrowserSessionManager>,
) -> Response {
    ws.max_message_size(1024)
        .on_upgrade(move |socket| serve(socket, manager))
}

async fn serve(mut socket: WebSocket, manager: BrowserSessionManager) {
    let Ok(Some(Ok(Message::Text(text)))) = tokio::time::timeout(OPEN_TIMEOUT, socket.recv()).await
    else {
        return;
    };
    let Ok(open) = serde_json::from_str::<Open>(&text) else {
        return;
    };
    let host = Host {
        id: open.host,
        manager,
    };
    if let Err(error) = run(&mut socket, &host, &open.tab).await {
        let _ = send(
            &mut socket,
            Message::Text(json!({"error":error}).to_string().into()),
        )
        .await;
    }
}

async fn run(socket: &mut WebSocket, host: &Host, tab: &str) -> Result<(), String> {
    host.manager
        .ensure_managed_browser_enabled()
        .map_err(|e| e.message)?;
    host.focus_page(tab).await?;
    let generations = host.active_generations(tab).await?;
    let (channel, frames) = mpsc::channel(1);
    let subscription = host
        .manager
        .subscribe_browser_frames(tab, generations, channel)
        .await
        .map_err(|e| e.message)?;
    let result = pump(socket, host, (&subscription, frames)).await;
    let _ = host
        .manager
        .unsubscribe_browser_frames(&subscription.subscription_id, subscription.generations)
        .await;
    result
}

async fn send(socket: &mut WebSocket, message: Message) -> Result<(), String> {
    tokio::time::timeout(WRITE_TIMEOUT, socket.send(message))
        .await
        .map_err(|_| "浏览器画面发送超时".to_string())?
        .map_err(|_| "浏览器画面连接已关闭".to_string())
}

async fn pump(
    socket: &mut WebSocket,
    host: &Host,
    (sub, mut frames): (&BrowserFrameSubscriptionSnapshot, mpsc::Receiver<Vec<u8>>),
) -> Result<(), String> {
    let ready = json!({"subscription":sub.subscription_id});
    send(socket, Message::Text(ready.to_string().into())).await?;
    let mut sync = tokio::time::interval(PAGE_SYNC);
    sync.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last = Value::Null;
    let mut painted = false;
    loop {
        tokio::select! {
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    let seq = text.parse::<u64>().map_err(|_| "无效的画面序号".to_string())?;
                    host.manager.acknowledge_browser_frame(&sub.subscription_id, sub.generations.clone(), seq)
                        .await.map_err(|e| e.message)?;
                }
                Some(Ok(Message::Pong(_))) => {},
                _ => return Ok(()),
            },
            frame = frames.recv() => {
                let Some(bytes) = frame else { return Err("浏览器画面已断开，请重试。".into()) };
                painted = true;
                send(socket, Message::Binary(bytes.into())).await?;
            }
            _ = sync.tick() => {
                if std::mem::take(&mut painted) {
                    let (host, tab) = (Host::clone(host), sub.browser_tab_id.clone());
                    tokio::spawn(async move { host.sync_title(&tab).await });
                }
                let next = host.snapshot().await;
                if next != last {
                    send(socket, Message::Text(json!({"snapshot":next}).to_string().into())).await?;
                    last = next;
                }
                if host.active_generations(&sub.browser_tab_id).await.is_err() { return Ok(()) }
            }
        }
    }
}
