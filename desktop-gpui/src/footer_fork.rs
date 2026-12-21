use crate::{composer_content::PromptDraft, service::Service, workspace::Workspace};
use gpui_kit::*;
use serde_json::{json, Value};

#[path = "edit_sent_message.rs"]
mod editor;

const BUSY: &str = "当前回合或排队消息尚未结束，请稍后再试。";
const UNAVAILABLE: &str = "此消息暂不支持原生编辑重发。";
const CHANGED: &str = "原会话或消息已变化，请重新打开后再试。";

#[derive(Clone, PartialEq)]
pub(crate) struct EditTarget {
    session: String,
    turn: String,
    message: Option<String>,
    supported: bool,
    images: usize,
    offset: usize,
}

impl EditTarget {
    pub(crate) fn read(raw: &Value, offset: usize, page: &Value) -> Option<Self> {
        if raw["role"] != "user" {
            return None;
        }
        let session = page["summary"]["external_id"]
            .as_str()
            .filter(|id| !id.is_empty())?;
        let turn = raw["id"].as_str().filter(|id| !id.is_empty())?;
        let blocks = raw["blocks"].as_array()?;
        Some(Self {
            session: session.into(),
            turn: turn.into(),
            message: raw["fork_message_id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned),
            supported: blocks
                .iter()
                .all(|b| b["type"] == "text" || b["type"] == "image"),
            images: blocks.iter().filter(|b| b["type"] == "image").count(),
            offset,
        })
    }

    fn payload(&self, original: &str, text: &str) -> Value {
        json!({
            "sessionId": self.session,
            "messageId": self.message.as_ref().unwrap_or(&self.turn),
            "edit": {"turnId": self.turn, "originalText": original, "text": text}
        })
    }

    fn resolve(&mut self, api: &Service, id: i32, original: &str) -> Result<(), String> {
        let page = api.history(id, (Some(self.offset + 1), true))?;
        let raw = page["turns"]
            .as_array()
            .and_then(|rows| rows.last())
            .ok_or(CHANGED)?;
        let saved = Self::read(raw, self.offset, &page).ok_or(CHANGED)?;
        let text = raw["blocks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if saved.session != self.session
            || saved.turn != self.turn
            || !saved.supported
            || saved.images != self.images
            || text != original
        {
            return Err(CHANGED.into());
        }
        self.message = Some(
            saved
                .message
                .ok_or("尚未找到这条消息的原生历史记录，请稍后重试。")?,
        );
        Ok(())
    }
}

impl Workspace {
    pub(crate) fn can_fork(&self) -> bool {
        self.fork_available
            && !self.fork_busy()
            && self
                .connection
                .as_ref()
                .zip(self.selected.as_ref())
                .is_some_and(|(binding, chat)| {
                    self.api
                        .as_ref()
                        .is_some_and(|api| api.owns_connection(chat.id, binding))
                })
    }

    fn fork_busy(&self) -> bool {
        self.fork_pending
            || self.pending
            || self.busy
            || self.streaming
            || self.delivery.submitting(self.tab_id())
    }

    pub(crate) fn edit_blocked(&self, target: &EditTarget) -> Option<&'static str> {
        let Some(chat) = &self.selected else {
            return Some(CHANGED);
        };
        if !target.supported || !self.side_eligible() {
            return Some(UNAVAILABLE);
        }
        if chat.agent_type == "claude_code" && target.offset == 0 {
            return Some("远山暂不支持编辑首条消息。");
        }
        if self.fork_busy() || self.cards.waiting() || self.controls.saving.is_some() {
            return Some(BUSY);
        }
        if self.connection.is_some() && !self.can_fork() {
            return Some("当前连接暂不支持编辑重发，或仍有消息排队。");
        }
        None
    }

    pub(crate) fn fork_at(&mut self, (session, message): (String, String), cx: &mut Context<Self>) {
        if !self.can_fork() {
            return;
        }
        let (Some(chat), Some(binding)) = (self.selected.clone(), self.connection.clone()) else {
            return;
        };
        let epoch = self.epoch;
        self.fork_pending = true;
        cx.notify();
        let target = json!({"sessionId": session, "messageId": message});
        let request = json!({"connectionId": binding, "conversationId": chat.id,
            "folderId": chat.folder_id, "target": target});
        self.run(
            cx,
            move |api| api.call::<Value>("acp_fork", request),
            move |s, result, cx| {
                s.refresh_sidebar(cx);
                if s.epoch != epoch || !s.active(chat.id) {
                    return;
                }
                s.fork_pending = false;
                if s.connection.as_ref() != Some(&binding) {
                    return;
                }
                if let Err(error) = result.and_then(|v| s.apply_fork(&v, (chat.id, binding), cx)) {
                    s.status = error;
                }
            },
        );
    }

    fn apply_fork(
        &mut self,
        reply: &Value,
        (id, binding): (i32, String),
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let fork = reply["forkedSessionId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("分叉回执缺少会话标识")?;
        if let Some(chat) = &mut self.selected {
            chat.external_id = Some(fork.into());
        }
        if let Some((_, chat)) = self.tabs.contexts.get_mut(&id) {
            chat.external_id = Some(fork.into());
        }
        self.watch.take();
        self.snapshot_after = None;
        self.tabs.event_cursor(id, &binding).set(None);
        self.history.clear();
        self.tail.clear();
        self.before = 0;
        self.failure = Default::default();
        self.status.clear();
        self.refresh_archived_reply(cx);
        self.observe(id, binding, cx);
        cx.notify();
        Ok(())
    }

    fn edit_failed(&mut self, reply: &mut Value, text: &str, cx: &mut Context<Self>) {
        let mut draft = PromptDraft::plain(text);
        if let Value::Array(blocks) = reply["editSendBlocks"].take() {
            draft.blocks = blocks;
        }
        self.failure.last_prompt = Some(draft);
        let message = reply["editSendError"]
            .as_str()
            .unwrap_or("编辑后的消息发送失败");
        self.show_send_error(message.into(), cx);
        cx.notify();
    }
}
