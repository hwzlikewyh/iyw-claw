use super::*;

impl Picker {
    pub(super) fn run(&mut self, (command, input): (&'static str, Value), cx: &mut Context<Self>) {
        if self.changing() || self.loading {
            return;
        }
        let key = match command {
            "computer_share_window" => input["targetId"].as_str().unwrap_or_default(),
            "computer_share_app" => input["appId"]
                .as_str()
                .or_else(|| input["targetId"].as_str())
                .unwrap_or_default(),
            "computer_share_screen" => "screen-share",
            "computer_request_permission" => "permission",
            _ => "bulk",
        };
        self.pending = Some((key.into(), input["level"].as_str().unwrap_or_default().into()));
        self.error = None;
        self.state_revision += 1;
        let revision = self.state_revision;
        self.notice.clear();
        let api = self.api.clone();
        cx.spawn(async move |view, cx| {
            let result = api
                .read_async::<Value>(cx.background_executor(), command, input)
                .await;
            let _ = view.update(cx, |s, cx| {
                s.pending = None;
                match result {
                    Ok(value) => s.apply_change((command, value, revision), cx),
                    Err(error) => s.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn apply_change(&mut self, (command, value, revision): (&str, Value, u64), cx: &mut Context<Self>) {
        let skipped = value["skipped"].as_u64().unwrap_or_default() as usize;
        if skipped > 0 {
            self.notice = crate::native_language::count_label(&label(&["picker", "skipped"]), skipped);
        }
        if command == "computer_request_permission" {
            self.load(true, cx);
            return;
        }
        // 旧请求回执不能覆盖更新的 computer://state。
        if revision != self.state_revision {
            return;
        }
        if command == "computer_revoke_all" {
            self.state = json!({"shared":[],"apps":[],"screen":null});
        } else if value.is_array() {
            self.state["shared"] = value;
        } else if command == "computer_share_windows" && value["shared"].is_array() {
            self.state["shared"] = value["shared"].clone();
        } else if value["shared"].is_array() {
            self.state = value;
        } else {
            self.load(false, cx);
        }
    }

    pub(super) fn pending_level(&self, target: &str, level: &str) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|(id, setting)| id == target && setting == level)
    }
}
