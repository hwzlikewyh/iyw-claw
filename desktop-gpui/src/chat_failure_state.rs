use super::ChatFailure;
use serde_json::Value;

impl ChatFailure {
    pub fn begin(&mut self, value: &crate::composer_content::PromptDraft, message_id: &str) {
        self.disconnected = false;
        self.retry_allowed = false;
        self.terminal_received = false;
        self.last_prompt = Some(value.clone());
        self.message_id = message_id.to_owned();
        self.accepted = None;
        self.history_start = None;
        self.history_id = None;
        self.needs_diagnosis = false;
        self.refresh_balance = false;
        self.retry = Default::default();
        self.diagnostics.cancel();
        self.title.clear();
        self.detail.clear();
        self.dismissed = false;
        self.expanded = false;
    }
    pub fn show(&mut self, raw: &str) {
        self.disconnected = crate::request_error::connection_error(raw).is_some();
        let error = crate::request_error::RequestError::read(raw);
        self.refresh_balance=crate::fusion_error::text(raw)==Some("insufficient_points");
        let title = error.title;
        let detail = error.detail;
        self.needs_diagnosis = error.diagnose;
        if title != self.title || detail != self.detail {
            self.expanded = false;
        }
        self.title = title.into();
        self.detail = detail;
        self.dismissed = false;
        self.retry_allowed = true;
    }
    pub fn baseline(&mut self, data: &Value) {
        self.last_snapshot = Self::snapshot_error(data).0;
    }

    pub fn accepted(&mut self, connection: &str, baseline: Option<&Value>) {
        let next = baseline
            .and_then(|s| s["turn_generation"].as_i64())
            .and_then(|n| n.checked_add(1));
        self.accepted = Some((connection.to_owned(), next));
    }

    pub(crate) fn is_prompt(&self, message_id: &str) -> bool {
        self.message_id == message_id
    }

    pub(crate) fn confirms_turn(&self, data: &Value) -> bool {
        self.accepted.as_ref().is_some_and(|(connection, generation)| {
            data["connection_id"].as_str() == Some(connection.as_str())
                && generation.is_some_and(|next| data["turn_generation"].as_i64() == Some(next))
        })
    }

    pub(crate) fn awaits_turn(&self, data: &Value) -> bool {
        self.accepted.as_ref().is_some_and(|(connection, generation)| {
            data["connection_id"].as_str() == Some(connection.as_str())
                && generation.zip(data["turn_generation"].as_i64())
                    .is_some_and(|(next, current)| current < next)
        })
    }

    fn observe_prompt(&mut self, data: &Value) {
        let pending = data["pending_user_message"]["message_id"].as_str();
        self.history_id = pending.map(str::to_owned);
        self.history_start = crate::turn_completion::millis(&data["activity"]["started_at"]);
        let Some((connection, generation)) = &mut self.accepted else {
            return;
        };
        let current = data["turn_generation"].as_i64();
        if data["connection_id"].as_str() == Some(connection.as_str()) {
            if pending == Some(self.message_id.as_str()) {
                *generation = current;
                return;
            }
            if pending.is_none() && generation.is_some() && *generation == current {
                return;
            }
        }
        self.last_prompt = None;
        self.accepted = None;
    }

    fn snapshot_error(data: &Value) -> (String, String, bool) {
        let active = data["session_failures"].as_array().and_then(|v| {
            v.iter()
                .rev()
                .find(|r| r["resolved"] != true && r["severity"] != "warning")
        });
        // 配置失败属于选择器，不能把已完成的回复标成请求失败并提供重发。
        let configuration_error = data["last_error"]["message"].as_str().is_some_and(|message|
            message.starts_with("Failed to set config option:") || message.starts_with("Failed to set mode:"));
        if active.is_none() && configuration_error && data["status"] == "connected" {
            return (String::new(), String::new(), false);
        }
        let message = active
            .and_then(|r| {
                r["details"]
                    .as_str()
                    .filter(|d| !d.is_empty())
                    .or_else(|| r["title"].as_str())
            })
            .or_else(|| {
                data["last_error"]["details"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
            })
            .or_else(|| data["last_error"]["message"].as_str())
            .unwrap_or("")
            .trim();
        let code = data["last_error"]["code"].as_str().unwrap_or("");
        let business=active.and_then(crate::fusion_error::code)
            .or_else(||active.is_none().then(||crate::fusion_error::code(&data["last_error"])).flatten());
        let message = if let Some(code)=business {
            format!("{code}\n{message}")
        } else if active.is_none() && !code.is_empty() {
            format!("{code}\n{message}")
        } else {
            message.to_owned()
        };
        let identity = if let Some(record) = active {
            format!("{}:{}:{message}", record["id"], record["revision"])
        } else if message.is_empty() {
            String::new()
        } else {
            format!("{}:{message}", data["turn_generation"])
        };
        let same_turn = active.is_none_or(|record| {
            record["id"] != "prompt-error" || record["revision"] == data["turn_generation"]
        });
        (identity, message, same_turn)
    }

    pub fn snapshot(&mut self, data: &Value) {
        self.observe_prompt(data);
        let (identity, message, same_turn) = Self::snapshot_error(data);
        if identity == self.last_snapshot {
            if !message.is_empty() {
                self.retry_allowed = same_turn;
            }
            return;
        }
        self.last_snapshot = identity;
        if message.is_empty() {
            self.title.clear();
            self.detail.clear();
            self.needs_diagnosis = false;
        } else {
            if self.accepted.is_none() {
                self.last_prompt = None;
            }
            self.show(&message);
            self.retry_allowed = same_turn;
        }
    }
}
