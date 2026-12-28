use crate::{composer_content::PromptDraft, workspace::Workspace};
use gpui_kit::{component::input::InputContent, *};
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[path = "composer_followup_request.rs"]
mod request;
#[path="composer_queue.rs"] mod queue;
#[path = "composer_staged_store.rs"] mod store;
#[path = "composer_staged.rs"] mod staged;
use request::Followup;
pub(crate) use request::Receipt;
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Behavior {
    #[default]
    Smart,
    Interrupt,
    Queue,
}
impl Behavior {
    pub const ALL: [Self; 3] = [Self::Smart, Self::Interrupt, Self::Queue];
    pub fn label(self) -> &'static str {
        match self {
            Self::Smart => "智能选择",
            Self::Interrupt => "始终打断",
            Self::Queue => "始终排队",
        }
    }
    fn path() -> Result<PathBuf, String> {
        crate::preferences_root().map(|p| p.join("message-queue-behavior.json"))
            .ok_or("无法定位工作台偏好目录".into())
    }
    fn load() -> Self {
        Self::path()
            .ok()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn save(self) -> Result<(), String> {
        std::fs::write(
            Self::path()?,
            serde_json::to_vec(&self).map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("无法保存回复时发送设置：{e}"))
    }
}
#[derive(Default)]
pub(crate) struct Delivery {
    pub behavior: Behavior,
    pub commands: Vec<String>,
    pub share_available: bool,
    queue: queue::Queue,
    attempts: HashMap<i32, Attempt>,
    staged: HashMap<i32, store::Batch>,
}

struct Attempt {
    id: String,
    window: AnyWindowHandle,
    content: InputContent,
    mode: Option<String>,
    behavior: Behavior,
    pending: bool,
    error: Option<String>,
}

impl Delivery {
    pub fn load() -> Self {
        Self {
            behavior: Behavior::load(),
            ..Default::default()
        }
    }
    pub fn reset(&mut self) {
        self.commands.clear();
        self.queue = Default::default();
    }
    pub fn forget(&mut self, chat: i32) {
        self.attempts.remove(&chat);
    }
    pub(crate) fn reset_account(&mut self) {
        self.staged.clear();
        self.attempts.clear();
        self.reset();
    }
    pub(crate) fn close(&mut self, chat: i32) {
        self.staged.remove(&chat);
        self.forget(chat);
    }
    pub fn submitting(&self, chat: Option<i32>) -> bool {
        chat.and_then(|id| self.attempts.get(&id)).is_some_and(|a| a.pending)
            || self.dispatching(chat)
    }
    pub fn retrying(&self, chat: Option<i32>, content: &InputContent) -> bool {
        chat.and_then(|id| self.attempts.get(&id))
            .is_some_and(|a| a.content == *content)
    }
    pub fn drafts(&self) -> impl Iterator<Item = &InputContent> {
        self.attempts.values().map(|a| &a.content)
    }
    pub fn failure(&self, chat: Option<i32>) -> Option<(&str, &str)> {
        let attempt = self.attempts.get(&chat?)?;
        Some((&attempt.id, attempt.error.as_deref()?))
    }
    pub fn sync(&mut self, data: &Value) {
        self.commands = data["available_commands"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| c["name"].as_str().map(str::to_owned))
            .collect();
    }
}
impl Workspace {
    pub(crate) fn followup_blocked(&self) -> bool {
        self.pending || self.uploading || self.controls.routes.saving || self.controls.saving.is_some()
            || self.delivery.submitting(self.tab_id())
    }

    pub(crate) fn retry_followup(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.followup_blocked() { return; }
        let Some(chat) = self.selected.as_ref() else {
            return;
        };
        let Some(attempt) = self.delivery.attempts.get(&chat.id) else {
            return;
        };
        if attempt.id != id || attempt.pending || attempt.error.is_none() {
            return;
        }
        match PromptDraft::read(
            attempt.content.clone(),
            (&chat.agent_type, &self.attachments),
        ) {
            Ok(draft) => self.submit_followup(draft, w, cx),
            Err(error) => {
                self.status = error;
                cx.notify();
            }
        }
    }

    pub(crate) fn submit_followup(
        &mut self,
        draft: PromptDraft,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.selected.clone() else {
            return;
        };
        if self.followup_blocked() || draft.blocks.is_empty() {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        let selection = self.connect_selection(cx);
        let mode = selection.mode.clone();
        let behavior = self.delivery.behavior;
        let retry = self.delivery.retrying(Some(chat.id), &draft.content);
        if !retry {
            self.delivery.forget(chat.id);
        }
        let attempt = self
            .delivery
            .attempts
            .entry(chat.id)
            .or_insert_with(|| Attempt {
                id: uuid::Uuid::new_v4().to_string(),
                window: w.window_handle(),
                content: draft.content.clone(),
                mode,
                behavior,
                pending: false,
                error: None,
            });
        attempt.pending = true;
        attempt.error = None;
        let request = Followup {
            account: self.home.account.chat_account(),
            chat,
            binding: self.connection.clone(),
            folder: self.project.clone(),
            selection,
            id: attempt.id.clone(),
            mode: attempt.mode.clone(),
            behavior: attempt.behavior,
            retry,
        };
        let chat_id = request.chat.id;
        let message_id = request.id.clone();
        let epoch = self.epoch;
        cx.spawn_in(w, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { request.submit(&api, draft) })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                s.finish_followup((chat_id, &message_id, epoch), result, (w, cx))
            });
        })
        .detach();
        cx.notify();
    }

    // 实时送达或删除可能早于请求回执。复用原草稿核对，迟到的同一回执会因尝试已移除而失效。
    pub(crate) fn settle_followup(&self, id: &str, receipt: Receipt, cx: &mut Context<Self>) {
        let Some(chat) = self.tab_id() else { return };
        if id.starts_with(store::PREFIX) {
            let id = id.to_owned();
            let owner = cx.weak_entity();
            cx.defer(move |cx| {
                let _ = owner.update(cx, |s, cx| s.ack_staged((chat, &id), receipt, cx));
            });
            return;
        }
        let Some(attempt) = self.delivery.attempts.get(&chat).filter(|a| a.id == id) else { return };
        let window = attempt.window;
        let owner = cx.weak_entity();
        let message = attempt.id.clone();
        let epoch = self.epoch;
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, w, cx| {
                let _ = owner.update(cx, |s, cx| {
                    s.finish_followup((chat, &message, epoch), Ok((receipt, None)), (w, cx));
                });
            });
        });
    }

    fn finish_followup(
        &mut self,
        (chat, id, epoch): (i32, &str, u64),
        result: Result<(Receipt, Option<String>), String>,
        (w, cx): (&mut Window, &mut Context<Self>),
    ) {
        let Some(attempt) = self.delivery.attempts.get_mut(&chat).filter(|a| a.id == id) else {
            return;
        };
        attempt.pending = false;
        let (receipt, binding) = match result {
            Err(error) => {
                attempt.error = Some(crate::request_error::sanitize(&error));
                cx.notify();
                return;
            }
            Ok(receipt) => receipt,
        };
        let original = attempt.content.clone();
        self.delivery.forget(chat);
        if self.active(chat) {
            if receipt.accepted() && self.draft.read(cx).content() == original {
                self.set_draft_content(crate::composer_plugin::retained(&original), w, cx);
            }
            self.status = receipt.label().into();
            if receipt.accepted() && !self.streaming && !self.busy && !self.pending {
                let binding = if self.epoch == epoch {
                    binding
                } else {
                    self.connection.clone()
                };
                if let Some(binding) = binding {
                    self.observe(chat, binding, cx);
                }
                self.load_history(false, cx);
            }
        } else if receipt.accepted() && self.drafts.get(&chat) == Some(&original) {
            self.tabs.forget_position(Some(chat));
            self.drafts.insert(chat, crate::composer_plugin::retained(&original));
        }
        self.retain_attachment_payloads(cx);
        cx.notify();
    }
}
