use super::*;
#[path = "settings_channel_runtime_detail.rs"]
mod detail;
#[path = "settings_channel_transcript.rs"]
mod transcript;
#[path = "settings_channel_runtime_view.rs"]
mod view;
const INTERVAL: Duration = Duration::from_secs(3);
pub(super) struct Runtime {
    host: Host,
    channels: Vec<Value>,
    channel: i64,
    query: Entity<InputState>,
    filter: &'static str,
    items: Vec<Value>,
    cursor: Value,
    loading: bool,
    more: bool,
    error: Option<String>,
    selected: Option<i64>,
    detail: Option<Entity<detail::Detail>>,
    generation: u64,
    poll: Option<Task<()>>,
    search: Option<Task<()>>,
    visible: bool,
}
impl Runtime {
    pub(super) fn new(
        host: Host,
        channels: Vec<Value>,
        initial: Option<i64>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let channel = initial
            .filter(|id| channels.iter().any(|c| c["id"] == *id))
            .or_else(|| channels.first().and_then(|c| c["id"].as_i64()))
            .unwrap_or_default();
        let query = cx.new(|cx| InputState::new(w, cx).placeholder(label(&["runtime", "search"])));
        cx.subscribe_in(&query, w, |s, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                s.generation += 1;
                s.items.clear();
                s.cursor = Value::Null;
                s.selected = None;
                s.detail = None;
                s.loading = false;
                s.more = false;
                s.search = Some(cx.spawn(async move |view, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(150))
                        .await;
                    let _ = view.update(cx, |s, cx| s.load(false, cx));
                }));
                cx.notify();
            }
        })
        .detach();
        cx.observe_window_visibility(w, |s, _, w, cx| {
            s.visible = w.is_visible();
            if s.visible {
                s.load(false, cx);
            }
            cx.notify();
        })
        .detach();
        let mut s = Self {
            host,
            channels,
            channel,
            query,
            filter: "all",
            items: vec![],
            cursor: Value::Null,
            loading: false,
            more: false,
            error: None,
            selected: None,
            detail: None,
            generation: 0,
            poll: None,
            search: None,
            visible: w.is_visible(),
        };
        s.poll = Some(cx.spawn(async move |view, cx| loop {
            cx.background_executor().timer(INTERVAL).await;
            if view
                .update(cx, |s, cx| {
                    if s.visible {
                        s.load(false, cx);
                    }
                })
                .is_err()
            {
                break;
            }
        }));
        s.load(false, cx);
        s
    }
    fn load(&mut self, more: bool, cx: &mut Context<Self>) {
        if self.loading || self.more || self.channels.is_empty() {
            return;
        }
        if more {
            self.more = true;
        } else {
            self.loading = true;
        }
        let (api, generation) = (self.host.api.clone(), self.generation);
        let params = json!({"channelId":self.channel,"before":if more{self.cursor.clone()}else{Value::Null},"search":self.query.read(cx).value().as_str()});
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.call::<Value>("list_chat_channel_conversations", json!({"params":params}))
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.generation != generation {
                    return;
                }
                s.loading = false;
                s.more = false;
                match result {
                    Ok(page) => {
                        let rows = page["items"].as_array().cloned().unwrap_or_default();
                        for row in rows {
                            if let Some(old) = s
                                .items
                                .iter_mut()
                                .find(|old| old["conversationId"] == row["conversationId"])
                            {
                                *old = row;
                            } else {
                                s.items.push(row);
                            }
                        }
                        if more || s.cursor.is_null() {
                            s.cursor = page["nextBefore"].clone();
                        }
                        s.error = None;
                        s.items.sort_by(|a, b| {
                            (active(b) || waiting(b))
                                .cmp(&(active(a) || waiting(a)))
                                .then_with(|| {
                                    text_value(b, "updatedAt").cmp(&text_value(a, "updatedAt"))
                                })
                                .then_with(|| {
                                    b["conversationId"]
                                        .as_i64()
                                        .cmp(&a["conversationId"].as_i64())
                                })
                        });
                    }
                    Err(error) => {
                        s.error = Some(error);
                        for row in &mut s.items {
                            row["phase"] = "unknown".into();
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn choose(&mut self, item: Value, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = item["conversationId"].as_i64() else {
            return;
        };
        if self.selected == Some(id) {
            return;
        }
        self.selected = Some(id);
        let (host, channel, owner) = (self.host.clone(), self.channel, cx.weak_entity());
        self.detail = Some(cx.new(|cx| detail::Detail::new((host, owner, channel, item), w, cx)));
        cx.notify();
    }
}
fn active(item: &Value) -> bool {
    matches!(
        item["phase"].as_str(),
        Some(
            "preparing"
                | "waiting_output"
                | "replying"
                | "running_tool"
                | "retrying"
                | "recovering"
                | "background"
        )
    )
}
fn waiting(item: &Value) -> bool {
    matches!(
        item["phase"].as_str(),
        Some("waiting_input" | "waiting_confirmation")
    )
}
