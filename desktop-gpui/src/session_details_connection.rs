use super::*;

impl Details {
    pub(super) fn sync_connection(&mut self, cx: &mut Context<Self>) {
        if self.summary["status"] != "in_progress" {
            self.watch = None;
            self.runtime = None;
            return;
        }
        if self.watch.is_some() {
            return;
        }
        let Some(id) = self.summary["id"].as_i64() else {
            return;
        };
        let api = self.api.clone();
        self.watch = Some(cx.spawn(async move |owner, cx| loop {
            let api = api.clone();
            let lookup = cx
                .background_executor()
                .spawn(async move {
                    let snapshot: Value = api.call(
                        "acp_get_session_snapshot_by_conversation",
                        json!({"conversationId":id}),
                    )?;
                    let stream = snapshot["connection_id"]
                        .as_str()
                        .map(|key| api.event_stream(key, snapshot["event_seq"].as_u64()))
                        .transpose()?;
                    Ok::<_, String>((
                        snapshot["status"]
                            .as_str()
                            .unwrap_or("disconnected")
                            .to_owned(),
                        stream,
                    ))
                })
                .await;
            let (status, mut stream) = lookup.unwrap_or_else(|_| ("unavailable".into(), None));
            if !update(&owner, status, cx) {
                break;
            }
            while let Some(mut socket) = stream.take() {
                let batch = cx
                    .background_executor()
                    .spawn(async move {
                        let frames = socket.read_batch().await?;
                        if frames.iter().any(|f| f["type"] == "detached") {
                            return Err("detached".into());
                        }
                        let status = latest(&frames);
                        Ok::<_, String>((socket, status))
                    })
                    .await;
                let Ok((next, changes)) = batch else {
                    break;
                };
                stream = Some(next);
                if let Some(status) = changes {
                    if !update(&owner, status, cx) {
                        return;
                    }
                }
            }
            cx.background_executor().timer(Duration::from_secs(5)).await;
        }));
    }
}

fn latest(frames: &[Value]) -> Option<String> {
    let mut latest = None;
    for frame in frames {
        match frame["type"].as_str() {
            Some("snapshot") => latest = frame["snapshot"]["status"].as_str(),
            Some("event") => latest = status(&frame["envelope"]).or(latest),
            Some("replay") => {
                for event in frame["events"].as_array().into_iter().flatten() {
                    latest = status(event).or(latest);
                }
            }
            _ => {}
        }
    }
    latest.map(str::to_owned)
}
fn status(event: &Value) -> Option<&str> {
    (event["type"] == "status_changed")
        .then(|| event["status"].as_str())
        .flatten()
}
fn update(owner: &WeakEntity<Details>, value: String, cx: &mut AsyncApp) -> bool {
    owner
        .update(cx, |s, cx| {
            if s.runtime.as_ref() != Some(&value) {
                s.runtime = Some(value);
                cx.notify();
            }
        })
        .is_ok()
}
