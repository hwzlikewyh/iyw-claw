use super::*;
use std::time::{Duration, Instant};
use crate::service::Notifications;
const RETRY: Duration = Duration::from_secs(10);

enum Event {
    Conversation(std::sync::Arc<serde_json::Value>),
    Reconnected,
    Connectors(i32,u64),
    AgentConfig,
    Automations,
    Connected,
    Catalog,
    Changed,
    Tick,
    Offline,
}
async fn read(api: &Service, socket: &mut Option<Notifications>) -> Event {
    const CHANNELS: &[&str] = &[
        "automation://changed", "app://acp-agents-updated", "mcp://conversation-selection",
        "bot-groups://catalog", "bot-groups://changed", "conversation://changed",
    ];
    let Some(connection) = socket.as_mut() else {
        let Ok(next) = api.notifications() else { return Event::Offline };
        *socket = Some(next);
        return Event::Connected;
    };
    let interval = Some(Duration::from_secs(1));
    let event = match connection.wait(CHANNELS, interval).await {
        Ok(Some(event)) => event,
        Ok(None) => return Event::Tick,
        Err(()) => {
            *socket = None;
            return Event::Offline;
        }
    };
    match event.channel.as_str() {
        "conversation://changed" => Event::Conversation(event.payload),
        "automation://changed" => Event::Automations,
        "app://acp-agents-updated" => Event::AgentConfig,
        "mcp://conversation-selection" => {
            let id = event.payload["conversationId"].as_i64().and_then(|v| i32::try_from(v).ok());
            let revision = event.payload["revision"].as_u64();
            id.zip(revision).map_or(Event::Tick, |(id, revision)| Event::Connectors(id, revision))
        }
        "bot-groups://catalog" => Event::Catalog,
        "bot-groups://changed" => Event::Changed,
        _ => Event::Tick,
    }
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
                        let event = read(&client, &mut socket).await;
                        (socket, event)
                    })
                    .await;
                socket = next;
                let event = match event {
                    Event::Connected if !std::mem::take(&mut first_connect) => Event::Reconnected,
                    Event::Offline => {
                        first_connect = false;
                        Event::Offline
                    }
                    other => other,
                };
                let offline = matches!(event, Event::Offline);
                let periodic = last.elapsed() >= RETRY;
                if periodic {
                    last = Instant::now();
                }
                if owner
                    .update(cx, |s, cx| {
                        if !s.visible {
                            return;
                        }
                        if let Event::Conversation(change) = event {
                            s.apply_conversation_change(&change, cx);
                            return;
                        }
                        if matches!(event, Event::Reconnected | Event::Connected | Event::Catalog | Event::Automations) && !s.automation_page_open() {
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
                        // 账户核对会撤销旧的列表请求。订阅失败时也要补读一次，避免侧栏一直空白。
                        if matches!(event, Event::Reconnected)
                            || matches!(event, Event::Connected | Event::Offline) && s.tree.changes.needs_refresh
                        {
                            s.refresh_sidebar(cx);
                        }
                        if matches!(event, Event::Reconnected | Event::Catalog)
                            || periodic && (offline || s.bots.catalog_error.is_some())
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
                if offline {
                    cx.background_executor().timer(RETRY).await;
                }
            }
        }));
    }
}
