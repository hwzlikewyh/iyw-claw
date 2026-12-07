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
        if !crate::composer_plugin::has_input(&content) { return; }
        if self.side_command(&content, window, cx) { return; }
        let chat = self.tab_id();
        if self.delivery.submitting(chat) { return; }
        let followup = self.streaming || self.busy || self.delivery.retrying(chat, &content);
        let agent = self
            .selected
            .as_ref()
            .map_or(self.agent.as_str(), |s| s.agent_type.as_str());
        match PromptDraft::read(content, (agent, &self.attachments)) {
            Ok(draft) if followup => self.submit_followup(draft,window,cx),
            Ok(draft) => self.submit_prompt(draft, window, cx),
            Err(error) => {
                self.status = error;
                cx.notify();
            }
        }
    }
    pub(super) fn submit_prompt(
        &mut self,
        draft: PromptDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending || self.busy || self.streaming || self.fork_pending || self.controls.saving.is_some()
            || self.delivery.submitting(self.tab_id()) || self.cards.waiting() {
            return;
        }
        if draft.blocks.is_empty() || self.uploading {
            return;
        }
        if self.api.is_none() {
            return;
        }
        let preparation = self.take_preparation(cx);
        let message_id = self.history.begin_prompt(&draft, cx);
        self.failure.begin(&draft, &message_id);
        self.watch.take();
        self.tail.clear();
        self.history.set_live_visible(false, cx);
        self.pending = true;
        self.composer_activity.update(cx,|s,cx|s.begin(cx));
        if self.draft.read(cx).content() == draft.content {
            self.draft
                .update(cx, |input, cx| input.set_value(crate::composer_plugin::retained(&draft.content), window, cx));
        }
        self.status.clear();
        cx.notify();
        self.connect_prompt((draft, message_id, preparation), window, cx);
    }

    fn connect_prompt(
        &self,
        (draft, message_id, preparation): (
            PromptDraft,
            String,
            Option<Task<Option<crate::session_preparation::Lease>>>,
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
            project,
            session,
            agent,
            skill: draft.skill.clone(),
            plugins: draft.plugins.clone(),
            draft_directory: self.auxiliary.as_ref().and_then(|p| p.read(cx).draft_directory.clone()).filter(|_| self.selected.is_none()),
            selection: self.connect_selection(cx),
        };
        cx.spawn_in(window, async move |view, cx| {
            let prepared = if let Some(task) = preparation {
                task.await
            } else {
                None
            };
            let result = cx
                .background_executor()
                .spawn(async move { api.start_conversation(request, prepared) })
                .await;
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
            Ok((binding, item, folder)) => {
                if !self.sessions.iter().any(|entry| entry.id == item.id) {
                    self.tree.revision += 1;
                    self.sessions.insert(0, item.clone());
                }
                let mut selection = self.selector_selection();
                selection.dirty = binding.is_err();
                if self.selected.is_none() {
                    if let Some(panel) = &self.auxiliary {
                        panel.update(cx, |p, cx| p.bind_draft(&folder, &item, cx));
                    }
                }
                let editor = self.selected.is_none().then(|| draft.plugins.iter()
                    .find(|p| p.app_key == "app-editor-open-editor").cloned()).flatten();
                self.bind_tab(&folder, &item);
                self.selected = Some(item.clone());
                self.reveal_tab(cx);
                self.controls
                    .selections
                    .insert(self.selector_scope(), selection);
                self.project = Some(folder.clone());
                self.rebuild_tree();
                if let Some(plugin) = editor {
                    self.reopen_plugin_panel(plugin, window, cx);
                }
                match binding {
                    Ok(conn) => self.prompt((item, folder, conn, draft, message_id), window, cx),
                    Err(message) => self.show_send_error(message, cx),
                }
            }
            Err(message) => self.show_send_error(message, cx),
        }
        cx.notify();
    }

    fn apply_snapshot(
        &mut self,
        result: Result<Option<Value>, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let data = match result {
            Ok(Some(data)) => data,
            other => {
                if let Some(chat)=&self.selected {self.tasks.forget(chat.id);}
                self.side.sync(&Value::Null, cx);
                self.connection = None;
                self.streaming = false;
                self.composer_activity.update(cx,|s,cx|s.reset(cx));
                self.failure.retry = Default::default();
                self.failure.diagnostics.cancel();
                self.cards = Default::default();
                self.draw_activity_border = false;
                if let Err(message) = other {
                    self.status = message;
                }
                self.load_history(false, cx);
                cx.notify();
                return false;
            }
        };
        // 提交准备阶段仍可能收到上一轮的新事件，不能提前把当前轮判为完成。
        if self.streaming && self.failure.awaits_turn(&data) {
            return true;
        }
        if self
            .snapshot_after
            .is_some_and(|seq| data["event_seq"].as_u64().is_some_and(|next| next <= seq))
        {
            return true;
        }
        self.snapshot_after = None;
        self.render_snapshot(data, cx)
    }

    fn render_snapshot(&mut self, data: Value, cx: &mut Context<Self>) -> bool {
        self.fork_available = data["fork_supported"] == true && data["status"] == "connected"
            && !data["agent_inputs"].as_array().is_some_and(|items| items.iter().any(|i| matches!(i["status"].as_str(),Some("waiting"|"dispatching"|"fallback_queued"))));
        if let Some(chat)=&self.selected {self.tasks.sync(chat.id,&data);}
        self.side.sync(&data, cx);
        self.delivery.sync(&data);
        self.session_usage.live = data["usage"].clone();
        self.sync_selectors(&data);
        self.history.sync_pending(&data, cx);
        let running = matches!(data["status"].as_str(), Some("connecting" | "prompting"));
        if !running && self.failure.confirms_turn(&data) {
            self.busy = false;
        }
        let changed = running != self.streaming;
        self.streaming = running;
        self.draw_activity_border = data["status"] == "prompting"
            && [
                "pending_permission",
                "pending_question",
                "pending_channel_confirmation",
            ]
            .iter()
            .all(|field| data[*field].is_null());
        if self.draw_activity_border {
            self.activity_label = crate::working_mark::phase(&data);
        }
        self.cards.sync(&data);
        self.sync_composer_activity(&data,cx);
        let has_live_content = data["live_message"]["content"]
            .as_array().is_some_and(|parts| !parts.is_empty());
        // 空闲快照可能比历史正文先到，只有归档成功后才交出当前显示的回复。
        if has_live_content && !self.tail.is_archived(&data) {
            self.tail.replace(&data, data["status"] == "prompting", cx);
        }
        self.history.set_live_visible(!self.tail.is_empty(), cx);
        self.history.tail_changed();
        self.failure.snapshot(&data);
        self.refresh_failure_balance(cx);
        self.sync_request_status(&data, cx);
        if changed && !running {
            self.refresh_sidebar(cx);
        }
        let queued = data["agent_inputs"].as_array().is_some_and(|items| items.iter().any(|item|
            matches!(item["status"].as_str(), Some("waiting" | "dispatching" | "fallback_queued"))));
        if !running && (changed || (!queued && !self.busy)) {
            self.load_history(false, cx);
        }
        cx.notify();
        running || self.busy || self.cards.waiting() || queued
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self.connection.clone() else {
            return;
        };
        self.run(
            cx,
            move |api| api.call::<Value>("acp_cancel", json!({"connectionId":conn})),
            |this, result, _| {
                this.status = result.map(|_| "已请求停止".into()).unwrap_or_else(|m| m)
            },
        );
    }
}

#[path = "workspace_prompt.rs"]
mod prompt;
#[path = "workspace_stream.rs"]
mod stream;
