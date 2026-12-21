use super::*;
use crate::appearance::Colors;
use gpui_kit::{
    assets::IconName,
    component::{
        button::{Button, ButtonVariants},
        h_flex,
        input::{Textarea, TextareaState},
        v_flex, Disableable, Icon,
    },
    prelude::FluentBuilder,
};
use serde_json::json;
#[path = "composer_queue_view.rs"]
mod view;

#[derive(Default)]
pub(super) struct Queue {
    items: Vec<Item>,
    busy: Option<uuid::Uuid>,
    editor: Option<Edit>,
    error: Option<String>,
}
struct Edit {
    id: String,
    original: String,
    input: Entity<TextareaState>,
}
impl Edit {
    fn matches(&self, item: &Item) -> bool {
        self.id == item.id && item.editable && !item.locked && self.original == item.text
    }
}
struct Item {
    id: String,
    text: String,
    locked: bool,
    failed: bool,
    editable: bool,
}
impl Item {
    fn parse(item: &Value, chat: i32) -> Option<Self> {
        if item["conversation_id"] != chat {
            return None;
        }
        let status = item["status"].as_str()?;
        if !matches!(status, "waiting" | "dispatching" | "fallback_queued" | "failed") {
            return None;
        }
        let payload = &item["payload"];
        let text = payload["display_text"].as_str()?;
        let editable = payload["blocks"]
            .as_array()
            .is_some_and(|b| b.len() == 1 && b[0]["type"] == "text" && b[0]["text"] == text);
        Some(Self {
            id: item["id"].as_str()?.into(),
            text: text.into(),
            editable,
            locked: status == "dispatching" || !item["force_batch_id"].is_null(),
            failed: status == "failed",
        })
    }
}
impl Queue {
    fn ids(&self) -> Vec<String> {
        self.items.iter().filter(|v| !v.locked).map(|v| v.id.clone()).collect()
    }
    fn sync(&mut self, rows: &[Value], chat: i32) {
        self.items = rows.iter().filter_map(|row| Item::parse(row, chat)).collect();
        if self.items.is_empty() && self.editor.is_none() {
            self.error = None;
        }
    }
}

impl Workspace {
    pub(crate) fn sync_queue(&mut self, data: &Value) {
        if let Some(chat) = self.tab_id() {
            self.delivery.queue.sync(data["agent_inputs"].as_array().map(Vec::as_slice).unwrap_or_default(), chat);
        }
    }
    fn queue_call(&mut self, command: &'static str, mut args: Value, cx: &mut Context<Self>) {
        let (Some(chat), Some(binding), Some(api)) = (self.tab_id(), self.connection.clone(), self.api.clone()) else {
            return;
        };
        let sending = command == "retry_agent_input" || args["change"]["action"] == "send_now";
        if sending && self.followup_blocked() {
            return;
        }
        let q = &mut self.delivery.queue;
        if q.busy.is_some() {
            return;
        }
        let edit = q.editor.as_ref().map(|e| (e.id.clone(), e.original.clone()));
        if let Some(editor) = &q.editor {
            if args["messageId"] != editor.id
                || args["change"]["action"] != "edit"
                || !q.items.iter().any(|item| editor.matches(item))
            {
                return;
            }
        }
        let token = uuid::Uuid::new_v4();
        q.busy = Some(token);
        q.error = None;
        args["conversationId"] = json!(chat);
        args["connectionId"] = json!(binding);
        cx.spawn(async move |view, cx| {
            let (result, rows) = cx
                .background_executor()
                .spawn(async move {
                    let result = check_original(&api, chat, edit).and_then(|_| api.call::<Value>(command, args));
                    let rows = api.call::<Vec<Value>>("list_agent_inputs", json!({"conversationId":chat}));
                    (result, rows)
                })
                .await;
            let _ = view.update(cx, |s, cx| {
                if s.delivery.queue.busy != Some(token) {
                    return;
                }
                let current = s.active(chat) && s.connection.as_ref() == Some(&binding);
                let q = &mut s.delivery.queue;
                q.busy = None;
                if !current {
                    cx.notify();
                    return;
                }
                if result.is_ok() {
                    q.editor = None;
                }
                q.error =
                    result.err().or_else(|| rows.as_ref().err().cloned()).map(|e| crate::request_error::sanitize(&e));
                if let Ok(rows) = rows {
                    q.sync(&rows, chat);
                }
                if !s.streaming && !s.busy && !s.pending {
                    s.observe(chat, binding, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

fn check_original(api: &crate::service::Service, chat: i32, edit: Option<(String, String)>) -> Result<(), String> {
    let Some((id, original)) = edit else { return Ok(()) };
    let rows = api.call::<Vec<Value>>("list_agent_inputs", json!({"conversationId":chat}))?;
    let item = rows.iter().find(|row| row["id"] == id).and_then(|row| Item::parse(row, chat));
    if item.is_some_and(|i| i.editable && !i.locked && i.text == original) {
        return Ok(());
    }
    Err("排队消息已变化，未覆盖原消息。请先复制草稿。".into())
}
