use super::*;
impl Channels {
    pub(super) fn run(
        &mut self,
        channel: Value,
        (command, input): (&'static str, Value),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = channel["id"].as_i64() else {
            return;
        };
        if !self.busy.insert(id) {
            return;
        }
        self.error = None;
        self.generation += 1;
        self.operation_errors.remove(&id);
        if command == "update_chat_channel" {
            if let Some(enabled) = input["enabled"].as_bool() {
                if let Some(row) = self.channels.iter_mut().find(|row| row["id"] == id) {
                    row["enabled"] = enabled.into();
                }
                self.statuses.retain(|status| status["channel_id"] != id);
                self.statuses.push(
                    json!({"channel_id":id,"status":if enabled{"connecting"}else{"disconnected"}}),
                );
            }
        }
        let api = self.api.clone();
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let result = api.call::<Value>(command, input)?;
                    if matches!(
                        command,
                        "quick_check_chat_channel" | "full_loop_chat_channel"
                    ) {
                        if result["roundtrip"].is_object()
                            && result["roundtrip"]["verified"] != true
                        {
                            return Err(result["roundtrip"]["details"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join("; "));
                        }
                        if let Some(stage) = result["readiness"]["stages"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .find(|v| v["ok"] != true)
                        {
                            return Err(stage["error"]
                                .as_str()
                                .or_else(|| stage["key"].as_str())
                                .unwrap_or("诊断失败")
                                .into());
                        }
                    }
                    Ok(result)
                })
                .await;
            let _ = view.update_in(cx, |s, _, cx| {
                s.busy.remove(&id);
                match result {
                    Ok(updated) => {
                        if command == "update_chat_channel" && updated["id"] == id {
                            if let Some(row) = s.channels.iter_mut().find(|row| row["id"] == id) {
                                *row = updated.clone();
                            }
                            if updated["runtime_status"] == "error" {
                                s.operation_errors.insert(
                                    id,
                                    updated["last_error"]
                                        .as_str()
                                        .unwrap_or("已保存，连接失败")
                                        .into(),
                                );
                            }
                        }
                        s.load(false, cx);
                    }
                    Err(error) => {
                        if let Some(row) = s.channels.iter_mut().find(|row| row["id"] == id) {
                            *row = channel;
                        }
                        s.operation_errors.insert(id, error);
                        s.load(false, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
