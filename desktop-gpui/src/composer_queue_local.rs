use super::{store::{Phase, CONFIRM}, *};

pub(super) enum Change {
    Delete,
    Edit(String),
    Move(usize),
    Send,
}

impl Workspace {
    pub(super) fn local_items(&self) -> Vec<Item> {
        let Some(batch) = self.tab_id().and_then(|id| self.delivery.staged.get(&id)) else {
            return Vec::new();
        };
        batch.items.iter().enumerate().map(|(i, entry)| Item {
            id: entry.id.clone(),
            local: true,
            text: entry.display.clone(),
            editable: entry.editable(),
            locked: entry.phase == Phase::Sending,
            failed: entry.phase == Phase::Blocked,
            progress: (i == 0).then(|| self.queue_progress(entry)).flatten(),
        }).collect()
    }

    pub(super) fn staged_hint(&self) -> Option<String> {
        let batch = self.delivery.staged.get(&self.tab_id()?)?;
        let head = batch.items.first()?;
        if let Some(message) = &batch.error { return Some(message.clone()); }
        match (head.persistent(), &head.phase) {
            (true, Phase::Blocked) => Some(CONFIRM.into()),
            (true, _) => Some("尚未发送 · 已暂存到本机".into()),
            (false, Phase::Blocked) => Some("请确认当前模型后重试发送。".into()),
            _ => None,
        }
    }

    pub(super) fn change_staged(&mut self, id: &str, change: Change, cx: &mut Context<Self>) {
        let Some(chat) = self.tab_id() else { return };
        let send = matches!(change, Change::Send);
        if self.delivery.dispatching(Some(chat)) || send && self.followup_blocked() { return; }
        let Some(batch) = self.delivery.staged.get_mut(&chat) else { return };
        let mut entries = batch.items.clone();
        let Some(index) = entries.iter().position(|item| item.id == id) else { return };
        let mut entry = entries.remove(index);
        match change {
            Change::Delete => {}
            Change::Edit(value) => {
                let Some(edit) = self.delivery.queue.editor.as_ref() else { return };
                if !entry.editable() || edit.original != entry.display || !edit.local || edit.id != id { return; }
                if value.trim().is_empty() || crate::side_question::parse(&value).is_some() { return; }
                // 已提交过的消息可能还有迟到的回执，新内容需独立确认。
                if entry.retry {
                    entry.id = format!("{}{}", store::PREFIX, uuid::Uuid::new_v4());
                    entry.retry = false;
                }
                entry.blocks[0]["text"] = value.clone().into();
                entry.display = value;
                entry.phase = Phase::Blocked;
                entries.insert(index, entry);
            }
            Change::Move(target) if target <= entries.len() => entries.insert(target, entry),
            Change::Move(_) => return,
            Change::Send => {
                entry.phase = Phase::Ready;
                entries.insert(0, entry);
            }
        }
        match batch.commit(entries) {
            Ok(()) => {
                for item in &mut batch.items {
                    if matches!(item.phase, Phase::Preparing(_) | Phase::Waiting) { item.phase = Phase::Ready; }
                }
                batch.error = None;
                batch.timer = None;
                self.delivery.queue.editor = None;
                self.delivery.queue.error = None;
                if send { self.retry_staged_model(cx); }
            }
            Err(message) => self.delivery.queue.error = Some(message.into()),
        }
        cx.notify();
    }

    fn retry_staged_model(&mut self, cx: &mut Context<Self>) {
        self.controls.error = None;
        if let Some(model) = self.controls.failed_model.take() {
            self.set_selector("model".into(), model, cx);
        }
    }
}
