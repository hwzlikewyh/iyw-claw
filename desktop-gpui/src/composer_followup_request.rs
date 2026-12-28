use super::{Behavior, PromptDraft};
use serde::Deserialize;
use serde_json::json;

pub(super) struct Followup {
    pub(super) account: crate::account_sidebar::ChatAccount,
    pub(super) chat: crate::service::Conversation,
    pub(super) binding: Option<String>,
    pub(super) folder: Option<crate::service::Project>,
    pub(super) selection: crate::selector_data::Selection,
    pub(super) id: String,
    pub(super) mode: Option<String>,
    pub(super) behavior: Behavior,
    pub(super) retry: bool,
}

impl Followup {
    pub(super) fn submit(
        &self,
        api: &crate::service::Service,
        draft: PromptDraft,
    ) -> Result<(Receipt, Option<String>), String> {
        self.account.verify(api)?;
        let stored = self.existing_receipt(api)?;
        if self.id.starts_with(super::store::PREFIX) && stored.as_ref().is_some_and(|item| {
            item.payload.as_ref().is_some_and(|payload| payload.display_text != draft.display)
        }) {
            return Err("后台已收到修改前的消息，请先核对排队内容。".into());
        }
        if let Some(item) = stored.as_ref().filter(|item| item.status != "failed") {
            return Ok((self.receipt(item)?, self.binding.clone()));
        }
        let folder = self.folder.as_ref().ok_or("工作目录不可用，草稿已保留")?;
        let target = (
            self.chat.id,
            self.chat.agent_type.as_str(),
            folder.path.as_str(),
        );
        for plugin in &draft.plugins {
            plugin.prepare(api, target)?;
        }
        if let Some(skill) = &draft.skill {
            api.prepare_scenario(skill, &self.chat.agent_type, Some(&folder.path))?;
        }
        // 待发重试必须使用刚才回读并确认过模型的那条连接。
        let binding = match (&self.binding, self.retry && !self.id.starts_with(super::store::PREFIX)) {
            (Some(binding), false) => binding.clone(),
            _ => match api.find(&self.chat)? {
                Some(binding) => binding,
                None => api.connect((folder, &self.chat, false), &self.selection)?,
            },
        };
        let ids =
            json!({"connectionId": binding, "conversationId": self.chat.id, "messageId": self.id});
        if stored.is_some() {
            let item = api.call("retry_agent_input", ids)?;
            return Ok((self.receipt(&item)?, Some(binding)));
        }
        let blocks = draft.prepared_blocks(api, target)?;
        let mut args = ids;
        args["payload"] = json!({"blocks":blocks,"display_text":draft.display,
            "mode_id":self.mode,"delivery":self.behavior});
        let item = api.call("submit_agent_input", args)?;
        Ok((self.receipt(&item)?, Some(binding)))
    }

    fn existing_receipt(
        &self,
        api: &crate::service::Service,
    ) -> Result<Option<StoredReceipt>, String> {
        if !self.retry {
            return Ok(None);
        }
        let items: Vec<StoredReceipt> =
            api.call("list_agent_inputs", json!({"conversationId": self.chat.id}))?;
        Ok(items
            .into_iter()
            .find(|item| item.id == self.id && item.conversation_id == self.chat.id))
    }

    fn receipt(&self, item: &StoredReceipt) -> Result<Receipt, String> {
        if item.id != self.id || item.conversation_id != self.chat.id {
            return Err("追加消息回执与原消息不匹配，草稿已保留".into());
        }
        match item.status.as_str() {
            "waiting" | "dispatching" | "fallback_queued" => Ok(Receipt::Queued),
            "consumed" => Ok(Receipt::Consumed),
            "deleted" => Ok(Receipt::Deleted),
            "failed" => Err(item
                .last_error
                .as_deref()
                .unwrap_or("追加消息失败，草稿已保留")
                .to_owned()),
            _ => Err("追加消息状态无法确认，草稿已保留".to_owned()),
        }
    }
}

#[derive(Deserialize)]
struct StoredReceipt {
    id: String,
    conversation_id: i32,
    status: String,
    last_error: Option<String>,
    payload: Option<StoredPayload>,
}

#[derive(Deserialize)]
struct StoredPayload {
    display_text: String,
}

pub(crate) enum Receipt {
    Queued,
    Consumed,
    Deleted,
}

impl Receipt {
    pub(crate) fn settled_item(item: &serde_json::Value) -> Option<(&str, Self)> {
        let receipt = match item["status"].as_str()? {
            "consumed" => Self::Consumed,
            "deleted" => Self::Deleted,
            _ => return None,
        };
        Some((item["id"].as_str()?, receipt))
    }

    pub(super) fn accepted(&self) -> bool {
        !matches!(self, Self::Deleted)
    }

    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::Queued => "消息已提交",
            Self::Consumed => "消息已送达",
            Self::Deleted => "追加消息已移除，草稿已保留",
        }
    }
}
