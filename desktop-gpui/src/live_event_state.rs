use serde_json::{json, Value};

#[derive(Default)]
pub(crate) struct LiveEvents {
    pub data: Value,
    pub cursor: Option<u64>,
    appended_text: String,
    text_only: bool,
}
impl LiveEvents {
    pub fn begin_batch(&mut self) {
        self.appended_text.clear();
        self.text_only = self.data["status"] == "prompting"
            && self.data["live_message"]["content"]
                .as_array()
                .and_then(|content| content.last())
                .is_some_and(|part| part["kind"] == "text");
    }
    pub fn text_delta(&self) -> Option<(&str, &str)> {
        if !self.text_only || self.appended_text.is_empty() {
            return None;
        }
        Some((
            self.data["live_message"]["id"].as_str()?,
            &self.appended_text,
        ))
    }
    pub fn snapshot(&mut self, data: Value) {
        self.text_only = false;
        self.cursor = data["event_seq"].as_u64();
        self.data = data;
    }
    pub fn apply(&mut self, frame: Value, connection: &str) -> (bool, bool) {
        match frame["type"].as_str() {
            Some("snapshot") if frame["connection_id"] == connection => {
                let mut data = frame["snapshot"].clone();
                data["event_seq"] = frame["event_seq"].clone();
                self.snapshot(data);
                (true, false)
            }
            Some("event") => self.envelope(&frame["envelope"], connection),
            Some("replay") if frame["connection_id"] == connection => frame["events"]
                .as_array()
                .into_iter()
                .flatten()
                .fold((false, false), |result, e| {
                    let next = self.envelope(e, connection);
                    (result.0 || next.0, result.1 || next.1)
                }),
            Some("detached") => (false, true),
            _ => (false, false),
        }
    }
    fn envelope(&mut self, event: &Value, connection: &str) -> (bool, bool) {
        if event["connection_id"] != connection {
            return (false, false);
        }
        let Some(seq) = event["seq"].as_u64() else {
            return (false, true);
        };
        if self.cursor.is_some_and(|cursor| seq <= cursor) {
            return (false, false);
        }
        if self.cursor.is_none_or(|cursor| seq != cursor + 1) {
            return (false, true);
        }
        let kind = match event["type"].as_str() {
            Some("content_delta") => "text",
            Some("thinking") => "thinking",
            _ => return (false, true),
        };
        let Some(text) = event["text"].as_str() else {
            return (false, true);
        };
        if !self.append(kind, text, connection, seq) {
            return (false, true);
        }
        if kind == "text" {
            self.appended_text.push_str(text);
        } else {
            self.text_only = false;
        }
        self.data["status"] = "prompting".into();
        self.data["event_seq"] = seq.into();
        if event["activity"].is_object() {
            self.data["activity"] = event["activity"].clone();
        }
        self.cursor = Some(seq);
        (true, false)
    }
    fn append(&mut self, kind: &str, text: &str, connection: &str, seq: u64) -> bool {
        if self.data["live_message"].is_null() {
            self.data["live_message"] = json!({"id":format!("live:{connection}:{seq}"),
                "role":"assistant", "content":[]});
        }
        let Some(content) = self.data["live_message"]["content"].as_array_mut() else {
            return false;
        };
        if let Some(last) = content.last_mut().filter(|v| v["kind"] == kind) {
            let Some(Value::String(value)) = last.get_mut("text") else {
                return false;
            };
            value.push_str(text);
        } else {
            content.push(json!({"kind":kind,"text":text}));
        }
        true
    }
}
