use crate::{
    composer_content::PromptDraft,
    service::{Conversation, Project},
    workspace::Workspace,
};
use gpui_kit::*;
use serde_json::{json, Value};
use std::time::Duration;

impl Workspace {
    pub fn active(&self, id: i32) -> bool {
        self.selected.as_ref().map(|s| s.id) == Some(id)
    }

    pub fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let content = self.draft.read(cx).content();
        if !crate::composer_plugin::has_input(&content) {
            return;
        }
        if self.side_command(&content, window, cx) {
            return;
        }
        let chat = self.tab_id();
        if self.controls.saving.is_some() || self.delivery.submitting(chat) {
            return;
        }
        if self.pending || self.busy {
            return;
        }
        if self.route_bot(&content, window, cx) { return; }
        let followup = self.streaming || self.delivery.retrying(chat, &content);
        let agent = self
            .selected
            .as_ref()
            .map_or(self.agent.as_str(), |s| s.agent_type.as_str());
        match PromptDraft::read(content, (agent, &self.attachments)) {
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
        let project = self
            .project
            .clone()
            .filter(|_| !self.home.independent || self.selected.is_some());
        let session = self.selected.clone();
        let agent = self
            .selected
            .as_ref()
            .map_or_else(|| self.agent.clone(), |s| s.agent_type.clone());
        let request = crate::service_start::StartRequest {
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
        };
        cx.spawn_in(window, async move |view, cx| {
            let result = async {
                let account = api.clone();
                cx.background_executor().spawn(async move { account.require_account() }).await?;
                let prepared = match preparation.and_then(|p| p.ready_task()) {
                    Some(task) => task.await,
                    None => None,
                };
                cx.background_executor().spawn(async move { api.start_conversation(request, prepared) }).await
            }.await;
            let _ = view.update_in(cx, |this, window, cx| {
                this.finish_connect((result, draft, message_id), window, cx);
            });
        })
        .detach();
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
            Result<(Result<String, String>, Conversation, Project), String>,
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
        ((binding, item, folder), draft, message_id): (
            (Result<String, String>, Conversation, Project),
            PromptDraft,
            String,
        ),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.sessions.iter().any(|entry| entry.id == item.id) {
            self.tree.revision += 1;
            self.sessions.insert(0, item.clone());
        }
        let editor = self
            .selected
            .is_none()
            .then(|| {
                draft
                    .plugins
                    .iter()
                    .find(|plugin| plugin.app_key == "app-editor-open-editor")
                    .cloned()
            })
            .flatten();
        let draft_tab = self.selected.is_none();
        let mut selection = self.selector_selection();
        selection.dirty = binding.is_err();
        self.bind_tab(&folder, &item);
        self.selected = Some(item.clone());
        self.reveal_tab(cx);
        self.controls.selections.insert(self.selector_scope(), selection);
        self.project = Some(folder.clone());
        self.rebuild_tree();
        if draft_tab {
            if let Some(panel) = &self.auxiliary {
                panel.update(cx, |panel, cx| panel.bind_draft(&folder, &item, cx));
            }
        }
        if let Some(plugin) = editor {
            self.reopen_plugin_panel(plugin, window, cx);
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
