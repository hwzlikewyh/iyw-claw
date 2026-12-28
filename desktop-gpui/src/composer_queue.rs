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
#[path = "composer_queue_local.rs"]
mod local;
#[path = "composer_queue_progress.rs"]
mod progress;

#[derive(Default)]
pub(super) struct Queue {
    items: Vec<Item>,
    current_prompt: Option<String>,
    busy: Option<uuid::Uuid>,
    editor: Option<Edit>,
    error: Option<String>,
}
impl crate::workspace::Workspace {
    pub(crate) fn queue_blocks_update(&self) -> bool {
        let queue = &self.delivery.queue;
        queue.editor.is_some() || queue.busy.is_some() || queue.items.iter().any(|item| !item.failed)
            || self.delivery.staged.values().any(|batch| !batch.items.is_empty())
    }
    pub(super) fn queue_pending(&self) -> bool {
        self.delivery.queue.items.iter().any(|item| !item.failed)
    }
    pub(super) fn queue_editing(&self) -> bool {
        self.delivery.queue.editor.is_some()
    }
}

struct Edit {
    window: AnyWindowHandle,
    id: String,
    local: bool,
    original: String,
    input: Entity<TextareaState>,
}
impl Edit {
    fn can_save(&self, cx: &App) -> bool {
        let value = self.input.read(cx).value();
        !value.trim().is_empty() && value.as_str() != self.original
            && (!self.local || crate::side_question::parse(&value).is_none())
    }

    fn restore_focus(self, draft: &Entity<TextareaState>, cx: &mut App) {
        let editor = self.input.read(cx).focus_handle(cx);
        let target = draft.read(cx).focus_handle(cx);
        cx.defer(move |cx| {
            let _ = self.window.update(cx, |_, w, cx| {
                if editor.is_focused(w) && target.is_rendered(w) {
                    w.focus(&target, cx);
                }
            });
        });
    }
    fn matches(&self, item: &Item) -> bool {
        self.id == item.id && self.local == item.local && item.editable && !item.locked && self.original == item.text
    }
}
struct Item {
    id: String,
    local: bool,
    progress: Option<progress::Progress>,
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
            local: false,
            progress: None,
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
        let current = self.current_prompt.as_deref();
        self.items = rows.iter()
            .filter(|row| !Workspace::current_prompt_receipt(row, current))
            .filter_map(|row| Item::parse(row, chat))
            .collect();
        if self.items.is_empty() && self.editor.is_none() {
            self.error = None;
        }
    }
}

impl Workspace {
    pub(crate) fn current_prompt_receipt(item: &Value, current: Option<&str>) -> bool {
        item["status"] == "dispatching"
            && current.is_some_and(|id| item["id"] == id)
            && (item["strategy"].is_null() || item["strategy"] == "deferred_next")
    }

    pub(crate) fn sync_queue(&mut self, data: &Value, cx: &mut Context<Self>) {
        let Some(chat) = self.tab_id() else { return };
        let current = data["pending_user_message"]["message_id"].as_str();
        let rows = data["agent_inputs"].as_array().map(Vec::as_slice).unwrap_or_default();
        self.sync_staged(data, rows, cx);
        if let Some(attempt) = self.delivery.attempts.get(&chat) {
            if current == Some(attempt.id.as_str()) {
                self.settle_followup(&attempt.id, Receipt::Consumed, cx);
            } else if let Some((id, receipt)) = rows.iter()
                .find(|row| row["conversation_id"] == chat && row["id"] == attempt.id)
                .and_then(Receipt::settled_item)
            {
                self.settle_followup(id, receipt, cx);
            }
        }
        let queue = &mut self.delivery.queue;
        if queue.current_prompt.as_deref() != current {
            queue.current_prompt = current.map(str::to_owned);
        }
        queue.sync(rows, chat);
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
                    if let Some(edit) = q.editor.take() {
                        edit.restore_focus(&s.draft, cx);
                    }
                }
                q.error =
                    result.err().or_else(|| rows.as_ref().err().cloned()).map(|e| crate::request_error::sanitize(&e));
                if let Ok(mut rows) = rows {
                    // 操作后的列表可能在出队前已读取，当前回合的旧等待记录不能补回。
                    if let Some(id) = q.current_prompt.as_deref() {
                        rows.retain(|row| row["id"] != id || row["status"] != "waiting");
                    }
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
