use super::*;
use crate::live_event_state::LiveEvents;

const FALLBACK_POLL: Duration = Duration::from_millis(150);
const FRAME_INTERVAL: Duration = Duration::from_millis(16);
const RECONNECT_INTERVAL: Duration = Duration::from_secs(2);

impl Workspace {
    pub fn observe(&mut self, id: i32, binding: String, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.connection = Some(binding.clone());
        if !self.visible {
            return;
        }
        self.watch = Some(cx.spawn(async move |view, cx| {
            let client = api.clone();
            let connection = binding.clone();
            let mut stream = cx
                .background_executor()
                .spawn(async move { client.event_stream(&connection, None) })
                .await
                .ok();
            let mut events = LiveEvents::default();
            let mut reconnect_at = std::time::Instant::now();
            loop {
                if stream.is_none() && reconnect_at.elapsed() >= RECONNECT_INTERVAL {
                    let client = api.clone();
                    let connection = binding.clone();
                    let cursor = events.cursor;
                    stream = cx
                        .background_executor()
                        .spawn(async move { client.event_stream(&connection, cursor) })
                        .await
                        .ok();
                    reconnect_at = std::time::Instant::now();
                }
                let mut changed = false;
                let mut refresh = stream.is_none();
                if let Some(mut socket) = stream.take() {
                    let (socket, result) = cx
                        .background_executor()
                        .spawn(async move {
                            let result = socket.read_batch();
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
                if changed && !apply(&view, (id, &binding), Ok(Some(events.data.clone())), cx) {
                    break;
                }
                if refresh {
                    let client = api.clone();
                    let connection = binding.clone();
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            client.call::<Option<Value>>(
                                "acp_get_session_snapshot",
                                json!({"connectionId":connection}),
                            )
                        })
                        .await;
                    if let Ok(Some(data)) = &result {
                        events.snapshot(data.clone());
                    }
                    if !apply(&view, (id, &binding), result, cx) {
                        break;
                    }
                }
                if stream.is_none() {
                    cx.background_executor().timer(FALLBACK_POLL).await;
                } else if changed {
                    cx.background_executor().timer(FRAME_INTERVAL).await;
                }
            }
        }));
    }
}
fn apply(
    view: &WeakEntity<Workspace>,
    (id, binding): (i32, &str),
    data: Result<Option<Value>, String>,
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
