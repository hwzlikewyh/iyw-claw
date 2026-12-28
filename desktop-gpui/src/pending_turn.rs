use super::{History, Turn};
use gpui_kit::*;
use serde_json::{json, Value};

impl History {
    pub(crate) fn begin_prompt(
        &mut self,
        draft: &crate::composer_content::PromptDraft,
        attachments: &crate::attachment::Payloads,
        cx: &mut App,
    ) -> String {
        let id = format!("optimistic-{}", uuid::Uuid::new_v4());
        let blocks = draft.pending_display_blocks(attachments);
        let raw = json!({"role":"user","blocks":blocks});
        let record = super::Record::read(&raw, 0, &mut Value::default());
        self.pending = Some((
            id.clone(),
            Turn::pending_record(record, cx),
        ));
        self.tail_changed();
        id
    }

    pub(crate) fn sync_pending(&mut self, snapshot: &Value, cx: &mut App) {
        let message = &snapshot["pending_user_message"];
        let Some(id) = message["message_id"].as_str() else {
            return;
        };
        if self.pending.as_ref().is_some_and(|(key, _)| key == id) {
            return;
        }
        self.pending = Some((
            id.to_owned(),
            Turn::pending(&json!({"role":"user","blocks":message["blocks"]}), cx),
        ));
        self.tail_changed();
    }

    pub(crate) fn clear_pending(&mut self) {
        if self.pending.take().is_some() {
            self.tail_changed();
        }
    }

    pub(crate) fn pending_row(&self) -> Option<(&str, &Turn)> {
        let (key, turn) = self.pending.as_ref()?;
        if self.records.iter().any(|record| &record.key == key) {
            return None;
        }
        Some((key, turn))
    }
}
