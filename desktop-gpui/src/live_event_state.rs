use crate::composer_delivery::Receipt;
use serde_json::{json, Value};
use std::{cell::Cell, rc::Rc};

#[derive(Default)]
pub(crate) struct LiveEvents {
    pub data: Value,
    cursor: Option<u64>,
    received: Rc<Cell<Option<u64>>>,
    completed_seq: Option<u64>,
    first_response: Option<(i64,i64)>,
    timing_gap: bool,
    appended_text: String,
    text_only: bool,
    pub completed: Vec<crate::turn_completion::Completion>,
    pub settled: Vec<(String, Receipt)>,
}
impl LiveEvents {
    pub fn new(received: Rc<Cell<Option<u64>>>) -> Self {
        Self { received, ..Default::default() }
    }

    pub fn replay_from(&self) -> Option<u64> {
        self.received.get()
    }

    pub fn caught_up(&self) -> bool {
        self.cursor.is_none_or(|cursor| self.replay_from().is_some_and(|seq| seq >= cursor))
    }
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
    pub fn snapshot(&mut self, data: Value) -> bool {
        let next = data["event_seq"].as_u64();
        // 轮询和重连的快照可能交错。回退游标会把已经出队的消息重新显示出来。
        if self.cursor.zip(next).is_some_and(|(old, new)| new < old) {
            return false;
        }
        if self.cursor != next && data["live_message"]["content"].as_array().is_some_and(|v|!v.is_empty())
            && self.first_response.is_none_or(|(start,_)|Some(start)!=crate::turn_completion::millis(&data["activity"]["started_at"])){
            self.timing_gap=true;
        }
        self.text_only = false;
        self.cursor = next;
        // 首次仅能取得 HTTP 快照时，从该基点开始保留后续重放机会。
        if self.replay_from().is_none() {
            self.received.set(self.cursor);
        }
        self.data = data;
        true
    }
    pub fn apply(&mut self, mut frame: Value, connection: &str) -> (bool, bool) {
        match frame["type"].as_str() {
            Some("snapshot") if frame["connection_id"] == connection => {
                let mut data = frame["snapshot"].take();
                data["event_seq"] = frame["event_seq"].clone();
                if !self.snapshot(data) {
                    return (false, false);
                }
                self.received.set(self.replay_from().max(self.cursor));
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
        if self.replay_from().is_none_or(|old| seq > old) {
            self.received.set(Some(seq));
            self.observe_receipt(event);
        }
        self.observe_timing(event);
        // HTTP 快照可以先于 WebSocket 到达，终态有独立的去重游标。
        if self.completed_seq.is_none_or(|old| seq > old) {
            if let Some(mut completion) = crate::turn_completion::Completion::from_event(event, &self.data) {
                completion.first_response_ms=self.first_response.filter(|(start,_)|*start==completion.started).map(|(_,ms)|ms);
                self.text_only = false;
                self.completed_seq = Some(seq);
                self.completed.push(completion);
            }
        }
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
    // 短回合可能在同一帧内结束，帧末快照已清空 pending_user_message。
    fn observe_receipt(&mut self, event: &Value) {
        let settled = match event["type"].as_str() {
            Some("user_message") => event["message_id"].as_str().map(|id| (id, Receipt::Consumed)),
            Some("agent_input_changed") => Receipt::settled_item(&event["item"]),
            _ => return,
        };
        if let Some((id, receipt)) = settled {
            self.settled.push((id.to_owned(), receipt));
        }
    }

    fn observe_timing(&mut self,event:&Value) {
        use crate::turn_completion::millis;
        if event["type"]=="user_message"{self.timing_gap=false;return;}
        let activity=&event["activity"];
        let Some(start)=millis(&activity["started_at"]) else{return};
        let field=match event["type"].as_str(){
            Some("content_delta") if event["text"].as_str().is_some_and(|s|!s.trim().is_empty())=>"text_at",
            Some("thinking") if event["text"].as_str().is_some_and(|s|!s.trim().is_empty())=>"thinking_at",
            Some("tool_call") if event["meta"]["contextCompaction"].is_null()=>"tool_started_at",
            Some("plan_update") if event["entries"].as_array().is_some_and(|v|!v.is_empty())=>"sampled_at",
            _=>return,
        };
        if self.timing_gap || self.first_response.is_some_and(|(key,_)|key==start){return;}
        if let Some(at)=millis(&activity[field]).filter(|at|*at>=start){self.first_response=Some((start,at-start));}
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
