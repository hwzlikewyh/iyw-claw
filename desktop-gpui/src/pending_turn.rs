use super::{History, Turn};
use gpui_kit::*;
use serde_json::{json, Value};

impl History {
    pub(crate) fn begin_prompt(&mut self, text: &str, cx: &mut App) -> String {
        let id = format!("optimistic-{}", uuid::Uuid::new_v4());
        self.pending = Some((
            id.clone(),
            Turn::read(
                &json!({"role":"user","blocks":[{"type":"text","text":text}]}),
                None,
                cx,
            ),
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
            Turn::read(&json!({"role":"user","blocks":message["blocks"]}), None, cx),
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
        if self.rows.iter().any(|(id, _)| id == key) {
            return None;
        }
        Some((key, turn))
    }
}
