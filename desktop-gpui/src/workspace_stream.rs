use super::*;
use crate::live_event_state::LiveEvents;
use crate::service::Service;

const FALLBACK_POLL: Duration = Duration::from_millis(150);
const RECONNECT_INTERVAL: Duration = Duration::from_secs(2);
const ACTIVE_SILENT_STREAM_REFRESH: Duration = Duration::from_secs(2);
const SILENT_STREAM_REFRESH: Duration = Duration::from_secs(8);

impl Workspace {
    pub fn observe(&mut self, id: i32, binding: String, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.connection = Some(binding.clone());
        let cursor = self.tabs.event_cursor(id, &binding);
        if cursor.get().is_none() {
            cursor.set(self.snapshot_after);
        }
        if !self.visible {
            self.sync_task_notifications(cx);
            return;
        }
        let cadence = self.frame_interval.clone();
        self.watch = Some(cx.spawn(async move |view, cx| {
            let mut events = LiveEvents::new(cursor);
            let subscribe = |since, cx: &AsyncApp| {
                let client = api.clone();
                let connection = binding.clone();
                cx.background_executor()
                    .spawn(async move { client.event_stream(&connection, since).ok() })
            };
            let mut stream = subscribe(events.replay_from(), cx).await;
            let mut reconnect_at = std::time::Instant::now();
            let mut last_sync = std::time::Instant::now();
            let mut settling: Option<std::time::Instant> = None;
            loop {
                events.begin_batch();
                let frame_started = std::time::Instant::now();
                let frame_interval = cadence.get();
                if stream.is_none() && reconnect_at.elapsed() >= RECONNECT_INTERVAL {
                    stream = subscribe(events.replay_from(), cx).await;
                    reconnect_at = std::time::Instant::now();
                }
                let mut changed = false;
                let mut refresh = stream.is_none();
                if let Some(mut socket) = stream.take() {
                    let (socket, result) = cx
                        .background_executor()
                        .spawn(async move {
                            let result = socket.read_for(frame_interval);
                            (socket, result)
                        })
                        .await;
                    if let Ok(frames) = result {
                        stream = Some(socket);
                        for frame in frames {
                            if frame["type"] == "detached" {
                                stream = None;
                            }
                            let next = events.apply(frame, &binding);
                            changed |= next.0;
                            refresh |= next.1;
                        }
                    } else {
                        refresh = true;
                    }
                }
                let turn_ended = !events.completed.is_empty();
                let silent_refresh = if events.data.is_null() || matches!(
                    events.data["status"].as_str(),
                    Some("connecting" | "prompting")
                ) {
                    ACTIVE_SILENT_STREAM_REFRESH
                } else {
                    SILENT_STREAM_REFRESH
                };
                if stream.is_some() && !changed && last_sync.elapsed() >= silent_refresh {
                    refresh = true;
                }
                if changed || refresh {
                    last_sync = std::time::Instant::now();
                }
                if turn_ended {
                    let completed = std::mem::take(&mut events.completed);
                    let _ = view.update(cx, |this, cx| {
                        if this.active(id) && this.connection.as_deref() == Some(binding.as_str()) {
                            this.history.record_completions(completed, cx);
                            cx.notify();
                        }
                    });
                }
                let mut active = !changed || apply_live(&view, (id, &binding), &events, cx);
                if refresh {
                    let result = read_snapshot(&api, &binding, cx).await;
                    let terminal = !matches!(result, Ok(Some(_)));
                    // HTTP 快照交给事件流持有，界面只借用，长回复不复制整棵 JSON。
                    let snapshot = match result {
                        Ok(Some(data)) => {
                            events.snapshot(data);
                            Ok(Some(&events.data))
                        }
                        Ok(None) => Ok(None),
                        Err(error) => Err(error),
                    };
                    active = apply(&view, (id, &binding), snapshot, cx);
                    if terminal {
                        break;
                    }
                }
                if turn_ended && active {
                    let _ = view.update(cx, |s, cx| {
                        if s.active(id) && s.connection.as_deref() == Some(&binding) {
                            s.refresh_archived_reply(cx);
                        }
                    });
                }
                if active && (changed || refresh) {
                    settling = None;
                } else if !active && settling.is_none() {
                    if !events.caught_up() && stream.is_none() {
                        stream = subscribe(events.replay_from(), cx).await;
                    }
                    settling = Some(std::time::Instant::now());
                }
                // 收齐快照之前已入队的事件，再释放连接，保留迟到的停止原因。
                if settling.is_some_and(|at| {
                    stream.is_none() || events.caught_up() || at.elapsed() >= RECONNECT_INTERVAL
                }) {
                    break;
                }
                if stream.is_none() {
                    cx.background_executor().timer(FALLBACK_POLL).await;
                } else if changed {
                    let remaining = frame_interval.saturating_sub(frame_started.elapsed());
                    if !remaining.is_zero() {
                        cx.background_executor().timer(remaining).await;
                    }
                }
            }
        }));
    }
}

async fn read_snapshot(api: &Service, binding: &str, cx: &AsyncApp) -> Result<Option<Value>, String> {
    let read = || {
        let api = api.clone();
        let binding = binding.to_owned();
        cx.background_executor().spawn(async move {
            api.call("acp_get_session_snapshot", json!({"connectionId": binding}))
        })
    };
    match read().await {
        Ok(snapshot) => Ok(snapshot),
        Err(_) => {
            cx.background_executor().timer(RECONNECT_INTERVAL).await;
            read().await
        }
    }
}

fn apply_live(
    view: &WeakEntity<Workspace>,
    (id, binding): (i32, &str),
    events: &LiveEvents,
    cx: &mut AsyncApp,
) -> bool {
    view.update(cx, |this, cx| {
        if !this.active(id) || this.connection.as_deref() != Some(binding) {
            return false;
        }
        if let Some((message, text)) = events
            .text_delta()
            .filter(|_| this.streaming && this.snapshot_after.is_none())
        {
            if this.tail.append_text(message, text, cx) {
                this.sync_request_status(&events.data, cx);
                this.sync_composer_activity(&events.data,cx);
                this.activity_label = "正在整理回复".into();
                this.history.tail_changed();
                cx.notify();
                return true;
            }
        }
        this.apply_snapshot(Ok(Some(&events.data)), cx)
    })
    .unwrap_or(false)
}
fn apply(
    view: &WeakEntity<Workspace>,
    (id, binding): (i32, &str),
    data: Result<Option<&Value>, String>,
    cx: &mut AsyncApp,
) -> bool {
    view.update(cx, |this, cx| {
        if !this.active(id) || this.connection.as_deref() != Some(binding) {
            return false;
        }
        this.apply_snapshot(data, cx)
    })
    .unwrap_or(false)
}
