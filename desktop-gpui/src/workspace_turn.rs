use crate::{
    composer_content::PromptDraft,
    service::{Conversation, Project},
    service_start::{PromptConnection, StartedConversation},
    workspace::Workspace,
};
use gpui_kit::*;
use serde_json::{json, Value};
use std::time::Duration;

impl Workspace {
    pub fn active(&self, id: i32) -> bool {
        self.selected.as_ref().map(|s| s.id) == Some(id)
    }

    pub(crate) fn send_blocked(&self) -> bool {
        self.dialog_count > 0 || self.pending || self.busy || self.uploading || self.fork_pending
            || self.controls.routes.saving || self.controls.saving.is_some() && !self.can_stage()
            || self.delivery.submitting(self.tab_id())
    }

    pub fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.send_blocked() || self.draft.read(cx).is_composing() { return; }
        let content = self.draft.read(cx).content();
        if !crate::composer_plugin::has_input(&content) {
            return;
        }
        if self.side_command(&content, window, cx) {
            return;
        }
        let chat = self.tab_id();
        if self.route_bot(&content, window, cx) { return; }
        if self.controls.failed_model.is_some() && self.controls.saving.is_none() {
            self.controls.error = Some("模型切换失败，运行时未确认所选模型。请重新选择后发送。".into());
            cx.notify();
            return;
        }
        let followup = self.streaming || self.delivery.retrying(chat, &content);
        let agent = self
            .selected
            .as_ref()
            .map_or(self.agent.as_str(), |s| s.agent_type.as_str());
        match PromptDraft::read(content, (agent, &self.attachments)) {
            Ok(draft) if self.should_stage(&draft.content) => self.enqueue_staged(draft, window, cx),
            Ok(draft) if followup => self.submit_followup(draft, window, cx),
            Ok(draft) => self.submit_prompt(draft, window, cx),
            Err(error) => {
                self.status = error;
                cx.notify();
            }
        }
    }
    pub(super) fn submit_prompt(&mut self, draft: PromptDraft, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending
            || self.busy
            || self.streaming
            || self.fork_pending
            || self.controls.saving.is_some()
            || self.controls.routes.saving
            || self.delivery.submitting(self.tab_id())
            || self.cards.waiting()
        {
            return;
        }
        if draft.blocks.is_empty() || self.uploading {
            return;
        }
        if self.api.is_none() {
            return;
        }
        if self.selected.is_none() && !self.agents.iter().any(|agent| agent.agent_type == self.agent) {
            self.status = "请在智能体设置中启用可用的智能体。".into();
            self.reload(cx);
            cx.notify();
            return;
        }
        let preparation = self.take_preparation(cx);
        let stale_binding = self.connection.clone().filter(|_| self.failure.disconnected);
        let message_id = self.history.begin_prompt(&draft, &self.attachments, cx);
        self.failure.begin(&draft, &message_id);
        self.watch.take();
        self.tail.clear();
        self.history.set_live_visible(false, cx);
        self.pending = true;
        self.composer_activity.update(cx, |s, cx| s.begin(cx));
        if self.draft.read(cx).content() == draft.content {
            self.set_draft_content(crate::composer_plugin::retained(&draft.content), window, cx);
        }
        self.status.clear();
        cx.notify();
        self.connect_prompt((draft, message_id, preparation, stale_binding), window, cx);
    }

    fn connect_prompt(
        &self,
        (draft, message_id, preparation, stale_binding): (
            PromptDraft,
            String,
            Option<crate::session_preparation::Preparation>,
            Option<String>,
        ),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let api = self.api.clone().expect("connected workspace");
        let request = self.start_request((&draft, stale_binding), cx);
        let check = self.home.account.pending_check(cx);
        let prior = self.home.account.checked.then_some(self.controls.epoch);
        cx.spawn_in(window, async move |view, cx| {
            let prepared = match preparation.and_then(|p| p.ready_task()) {
                Some(task) => task.await,
                None => None,
            };
            // 只在身份尚未确认时等正在执行的那一次检查。主窗应用结果后释放发送端。
            let waiting = check.is_some();
            if let Some(mut check) = check {
                let _ = check.changed().await;
            }
            let Ok((epoch, account)) = view.update(cx, |s, _| {
                (s.controls.epoch, s.prompt_account(prior, waiting))
            }) else { return };
            let result = cx.background_executor().spawn(async move {
                account?.verify(&api)?;
                api.start_conversation(request, prepared)
            }).await;
            let _ = view.update_in(cx, |this, window, cx| {
                let result = if this.controls.epoch != epoch {
                    Err(crate::account_sidebar::ACCOUNT_CHANGED.into())
                } else if this.home.account.profile.workspace_pending {
                    Err("请先完成账户工作空间选择".into())
                } else {
                    result
                };
                this.finish_connect((result, draft, message_id), window, cx);
            });
        })
        .detach();
    }

    fn start_request(&self, (draft, stale_binding): (&PromptDraft, Option<String>), cx: &App) -> crate::service_start::StartRequest {
        let project = self
            .project
            .clone()
            .filter(|_| !self.home.independent || self.selected.is_some());
        let session = self.selected.clone();
        let agent = self
            .selected
            .as_ref()
            .map_or_else(|| self.agent.clone(), |s| s.agent_type.clone());
        crate::service_start::StartRequest {
            stale_binding,
            project,
            session,
            agent,
            skill: draft.skill.clone(),
            plugins: draft.plugins.clone(),
            draft_directory: self
                .auxiliary
                .as_ref()
                .and_then(|p| p.read(cx).draft_directory.clone())
                .filter(|_| self.selected.is_none()),
            selection: self.connect_selection(cx),
        }
    }

    pub(crate) fn connect_selection(&self, cx: &App) -> crate::selector_data::Selection {
        let mut selection = self.selector_selection();
        selection.connect_response_style = crate::display_preferences::Display::current(cx)
            .conversation
            .response_style
            .key()
            .into();
        selection
    }

    fn finish_connect(
        &mut self,
        prepared: (
            Result<StartedConversation, String>,
            PromptDraft,
            String,
        ),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (result, draft, message_id) = prepared;
        self.pending = false;
        if !matches!(&result, Ok((Ok(_), _, _))) {
            self.restore_failed_draft(&draft, window, cx);
        }
        match result {
            Ok(started) => self.finish_started_conversation((started, draft, message_id), window, cx),
            Err(message) => self.fail_connect(message, cx),
        }
        cx.notify();
    }

    fn finish_started_conversation(
        &mut self,
        ((binding, mut item, folder), draft, message_id): (
            StartedConversation,
            PromptDraft,
            String,
        ),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = self.sessions.iter().find(|entry| entry.id == item.id);
        let added = current.is_none();
        if let Some(row) = current {
            item.title.clone_from(&row.title);
            if item.external_id.is_none() { item.external_id.clone_from(&row.external_id); }
        }
        if added {
            self.tree.revision += 1;
            self.sessions.insert(0, item.clone());
        }
        let draft_tab = self.selected.is_none();
        let mut selection = self.selector_selection();
        selection.dirty = binding.is_err();
        self.bind_tab(&folder, &item);
        self.selected = Some(item.clone());
        self.controls.selections.insert(self.selector_scope(), selection);
        self.project = Some(folder.clone());
        if added {
            self.rebuild_tree();
        }
        if draft_tab {
            self.reveal_tab(cx);
            if let Some(panel) = &self.auxiliary {
                panel.update(cx, |panel, cx| panel.bind_draft(&folder, &item, cx));
            }
            if let Some(editor) = draft.plugins.iter().find(|p| p.app_key == "app-editor-open-editor") {
                self.reopen_plugin_panel(editor.clone(), window, cx);
            }
        }
        match binding {
            Ok(connection) => self.prompt((item, folder, connection, draft, message_id), window, cx),
            Err(error) => self.fail_connect(error, cx),
        }
    }

    fn fail_connect(&mut self, error: String, cx: &mut Context<Self>) {
        self.show_send_error(error, cx);
        self.refresh_sidebar(cx);
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self.connection.clone() else {
            return;
        };
        self.run(
            cx,
            move |api| api.call::<Value>("acp_cancel", json!({"connectionId":conn})),
            |this, result, _| this.status = result.map(|_| "已请求停止".into()).unwrap_or_else(|m| m),
        );
    }
}

#[path = "workspace_prompt.rs"]
mod prompt;
#[path = "workspace_stream.rs"]
mod stream;

#[path = "workspace_snapshot.rs"]
mod snapshot;
