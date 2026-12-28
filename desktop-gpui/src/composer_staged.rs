use super::{store::*, *};
use std::time::Duration;

#[path = "composer_staged_dispatch.rs"]
mod dispatch;

const SETUP_TIMEOUT: Duration = Duration::from_secs(30);

impl Delivery {
    pub(crate) fn awaiting_setup(&self, chat: Option<i32>) -> bool {
        chat.and_then(|id| self.staged.get(&id))
            .and_then(|batch| batch.items.first())
            .is_some_and(|head| matches!(head.phase, Phase::Waiting | Phase::Sending))
    }

    pub(crate) fn dispatching(&self, chat: Option<i32>) -> bool {
        chat.and_then(|id| self.staged.get(&id))
            .and_then(|batch| batch.items.first())
            .is_some_and(|head| head.phase == Phase::Sending)
    }

    pub(crate) fn pause_staged(&mut self, chat: i32) {
        let Some(batch) = self.staged.get_mut(&chat) else { return };
        batch.timer = None;
        for entry in &mut batch.items {
            if entry.phase != Phase::Sending { entry.phase = Phase::Blocked; }
        }
    }
}

impl Batch {
    fn block(&mut self, error: String) {
        if let Some(head) = self.items.first_mut() {
            head.phase = Phase::Blocked;
        }
        self.error = Some(error);
        self.timer = None;
    }

    fn arm_timeout(&mut self, chat: i32, cx: &mut Context<Workspace>) {
        let Some(head) = self.items.first() else { return };
        if self.timer.as_ref().is_some_and(|(id, _)| *id == head.id) { return; }
        let message = head.id.clone();
        let timer = cx.spawn(async move |owner, cx| {
            cx.background_executor().timer(SETUP_TIMEOUT).await;
            let _ = owner.update(cx, |s, cx| {
                let Some(batch) = s.delivery.staged.get_mut(&chat) else { return };
                if batch.items.first().is_some_and(|item| item.id == message && item.phase != Phase::Sending) {
                    eprintln!("待发消息准备超时，会话={chat}");
                    batch.block(STALLED.into());
                    cx.notify();
                }
            });
        });
        self.timer = Some((head.id.clone(), timer));
    }
}

impl Workspace {
    fn staged_path(&self) -> Option<PathBuf> {
        path(&self.home.account.profile, self.selected.as_ref()?)
    }

    pub(crate) fn can_stage(&self) -> bool {
        self.home.account.profile.logged_in && !self.home.account.profile.workspace_pending
            && self.home.account.profile.user_id.as_deref().is_some_and(|id| !id.trim().is_empty())
            && self.selected.as_ref().and_then(|s| s.external_id.as_deref()).is_some_and(|s| !s.trim().is_empty())
            && self.project.as_ref().is_some_and(|p| !p.path.trim().is_empty())
    }

    pub(crate) fn should_stage(&self, content: &InputContent) -> bool {
        if !self.can_stage() || self.delivery.retrying(self.tab_id(), content) { return false; }
        self.controls.saving.is_some() || self.failure.disconnected
            || self.tab_id().is_some_and(|id| !self.delivery.staged.contains_key(&id))
            || self.connection.as_deref().is_none_or(|id| self.controls.drift.preparing(id))
            || self.tab_id().and_then(|id| self.delivery.staged.get(&id)).is_some_and(|b| !b.items.is_empty())
            || !self.streaming && self.queue_pending()
    }

    pub(crate) fn restore_staged(&mut self, cx: &mut Context<Self>) {
        let (Some(chat), Some(file)) = (self.tab_id(), self.staged_path()) else { return };
        if self.delivery.staged.get(&chat).is_some_and(|batch| batch.path == file) { return; }
        self.delivery.staged.remove(&chat);
        let ticket = (self.epoch, self.controls.epoch);
        cx.spawn(async move |owner, cx| {
            let opened = cx.background_executor().spawn(async move { Batch::open(file) }).await;
            let _ = owner.update(cx, |s, cx| {
                if ticket != (s.epoch, s.controls.epoch) || !s.active(chat) || s.delivery.staged.contains_key(&chat) {
                    return;
                }
                match opened {
                    Ok(batch) => {
                        if !batch.items.is_empty() { cx.notify(); }
                        s.delivery.staged.insert(chat, batch);
                    }
                    Err(message) => {
                        s.status = message.into();
                        cx.notify();
                    }
                }
            });
        }).detach();
    }

    pub(crate) fn enqueue_staged(&mut self, draft: PromptDraft, w: &mut Window, cx: &mut Context<Self>) {
        if draft.blocks.is_empty() || self.uploading || self.fork_pending || self.cards.waiting() { return; }
        let Some(chat) = self.tab_id() else { return };
        let content = draft.content.clone();
        let mode = self.selector_selection().mode;
        let entry = Entry::new(draft, mode);
        match self.append_staged(chat, entry) {
            Ok(()) => {
                if self.draft.read(cx).content() == content {
                    self.set_draft_content(crate::composer_plugin::retained(&content), w, cx);
                    self.retain_attachment_payloads(cx);
                }
                self.status.clear();
            }
            Err(error) => {
                eprintln!("保存待发消息失败，会话={chat}，原因={error}");
                self.status = error.into();
            }
        }
        cx.notify();
    }

    fn append_staged(&mut self, chat: i32, entry: Entry) -> Result<(), &'static str> {
        let file = self.staged_path().ok_or(STORAGE_ERROR)?;
        if self.delivery.staged.get(&chat).is_none_or(|batch| batch.path != file) {
            self.delivery.staged.insert(chat, Batch::open(file)?);
        }
        let batch = self.delivery.staged.get_mut(&chat).ok_or(STORAGE_ERROR)?;
        let mut items = batch.items.clone();
        items.push(entry);
        batch.commit(items)
    }

    pub(crate) fn drive_staged(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = self.tab_id() else { return };
        if self.delivery.staged.get(&chat).is_none_or(|b| b.items.is_empty()) { return; }
        if self.controls.routes.saving || !self.visible || self.page_view.is_some() || self.queue_editing() || self.fork_pending
            || self.pending || self.busy || self.cards.waiting() || self.delivery.submitting(Some(chat)) {
            return;
        }
        let Some(batch) = self.delivery.staged.get_mut(&chat) else { return };
        let Some(head) = batch.items.first() else { return };
        if head.phase == Phase::Blocked { return; }
        batch.arm_timeout(chat, cx);
        if self.controls.saving.is_some() || batch.items[0].phase != Phase::Ready { return; }
        if let Some(error) = self.controls.error.clone() {
            batch.block(error);
            return;
        }
        if self.controls.failed_model.is_some() {
            batch.block("请重新确认所选模型后重试。".into());
            return;
        }
        self.prepare_staged(cx);
    }

    pub(super) fn sync_staged(&mut self, data: &Value, rows: &[Value], cx: &mut Context<Self>) {
        let Some(chat) = self.tab_id() else { return };
        let Some(batch) = self.delivery.staged.get_mut(&chat) else { return };
        let Some(head) = batch.items.first_mut() else { return };
        if head.phase == Phase::Waiting && data["selectors_ready"] == true
            && matches!(data["status"].as_str(), Some("connected" | "prompting")) {
            head.phase = Phase::Ready;
        }
        let id = head.id.clone();
        if data["pending_user_message"]["message_id"] == id {
            self.settle_followup(&id, Receipt::Consumed, cx);
        } else if let Some(row) = rows.iter().find(|row| row["id"] == id && row["conversation_id"] == chat) {
            if let Some((_, receipt)) = Receipt::settled_item(row) {
                self.settle_followup(&id, receipt, cx);
            } else if matches!(row["status"].as_str(), Some("waiting" | "dispatching" | "fallback_queued")) {
                self.settle_followup(&id, Receipt::Queued, cx);
            }
        }
    }

    pub(super) fn ack_staged(&mut self, (chat, id): (i32, &str), receipt: Receipt, cx: &mut Context<Self>) {
        let Some(batch) = self.delivery.staged.get_mut(&chat) else { return };
        let Some(index) = batch.items.iter().position(|item| item.id == id) else { return };
        let mut next = batch.items.clone();
        next.remove(index);
        if let Err(error) = batch.commit(next) {
            batch.block(error.into());
        } else if index == 0 {
            batch.timer = None;
            batch.error = None;
            if self.active(chat) && receipt.accepted() {
                self.status = receipt.label().into();
                if !self.streaming && !self.busy && !self.pending {
                    if let Some(binding) = self.connection.clone() { self.observe(chat, binding, cx); }
                    if matches!(receipt, Receipt::Consumed) { self.load_history(false, cx); }
                }
            }
        }
        cx.notify();
    }
}
