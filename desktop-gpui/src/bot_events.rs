use super::*;
use std::time::{Duration, Instant};
use tungstenite::{Error, Message as Frame, WebSocket};
type Socket = WebSocket<std::net::TcpStream>;
const RETRY: Duration = Duration::from_secs(10);
const IDLE: Duration = Duration::from_secs(1);

enum Event {
    Connectors(i32,u64),
    AgentConfig,
    Automations,
    Connected,
    Catalog,
    Changed,
    Tick,
    Offline,
}
fn read(api: &Service, socket: &mut Option<Socket>) -> Event {
    if socket.is_none() {
        let Ok(mut next) = api.notification_socket() else { return Event::Offline };
        let _ = next.get_mut().set_read_timeout(Some(IDLE));
        *socket = Some(next);
        return Event::Connected;
    }
    let start = Instant::now();
    while start.elapsed() < IDLE {
        match socket.as_mut().unwrap().read() {
            Ok(Frame::Text(text)) if text.contains("bot-groups://") || text.contains("mcp://conversation-selection") || text.contains("app://acp-agents-updated") || text.contains("automation://changed") => {
                let Ok(data) = serde_json::from_str::<Value>(&text) else { continue };
                match data["channel"].as_str() {
                    Some("automation://changed") => return Event::Automations,
                    Some("app://acp-agents-updated") => return Event::AgentConfig,
                    Some("mcp://conversation-selection") => {
                        let payload=&data["payload"];
                        if let (Some(id),Some(revision))=(payload["conversationId"].as_i64().and_then(|v|i32::try_from(v).ok()),payload["revision"].as_u64()){
                            return Event::Connectors(id,revision);
                        }
                    }
                    Some("bot-groups://catalog") => return Event::Catalog,
                    Some("bot-groups://changed") => return Event::Changed,
                    _ => {}
                }
            }
            Err(Error::Io(e))
                if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) =>
            {
                return Event::Tick
            }
            Ok(Frame::Close(_)) | Err(_) => {
                *socket = None;
                return Event::Offline;
            }
            _ => {}
        }
    }
    Event::Tick
}
impl Workspace {
    pub(super) fn watch_bots(&mut self, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.bots.watch = Some(cx.spawn(async move |owner, cx| {
            let mut socket = None;
            let mut last = Instant::now();
            let mut first_connect = true;
            loop {
                let client = api.clone();
                let (next, event) = cx
                    .background_executor()
                    .spawn(async move {
                        let event = read(&client, &mut socket);
                        (socket, event)
                    })
                    .await;
                socket = next;
                let event = match event {
                    Event::Connected if !std::mem::take(&mut first_connect) => Event::Catalog,
                    Event::Offline => {
                        first_connect = false;
                        Event::Offline
                    }
                    other => other,
                };
                if matches!(event, Event::Offline) {
                    cx.background_executor().timer(RETRY).await;
                }
                let periodic = last.elapsed() >= RETRY;
                if periodic {
                    last = Instant::now();
                }
                if owner
                    .update(cx, |s, cx| {
                        if !s.visible {
                            return;
                        }
                        if matches!(event, Event::Connected | Event::Catalog | Event::Automations) && !s.automation_page_open() {
                            s.refresh_automation_badge(cx);
                        }
                        if let Event::Automations=event {return;}
                        if let Event::AgentConfig=event {
                            s.check_config_change(cx);
                            return;
                        }
                        if let Event::Connectors(id,revision)=event {
                            s.check_connector_change(id,revision,cx);
                            return;
                        }
                        if matches!(event, Event::Catalog | Event::Offline)
                            || periodic && s.bots.catalog_error.is_some()
                        {
                            s.refresh_bots(cx);
                            return;
                        }
                        let chat = s.bots.chat.topic.filter(|_| s.page_view.is_none());
                        let Some(topic) = s.displayed_topic().or(chat) else { return };
                        let Some(thread) = s.bots.thread(topic) else { return };
                        let running = thread.running();
                        let changed = matches!(event, Event::Changed);
                        let reread = changed || periodic && (running || thread.error.is_some());
                        if changed || running || !s.bots.cards.is_empty() {
                            s.poll_bot_cards(cx);
                        }
                        if reread {
                            s.read_thread(topic, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }
}
