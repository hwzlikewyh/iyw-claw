use crate::{
    composer_content::PromptDraft,
    service::{Conversation, Project},
    transcript,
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
        let agent = self
            .selected
            .as_ref()
            .map_or(self.agent.as_str(), |s| s.agent_type.as_str());
        match PromptDraft::read(content, (agent, &self.attachments)) {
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
        if self.pending || self.busy || self.streaming || self.controls.saving.is_some() {
            return;
        }
        if draft.blocks.is_empty() || self.uploading {
            return;
        }
        if self.api.is_none() {
            return;
        }
        self.failure.begin(&draft);
        let message_id = self.history.begin_prompt(&draft.display, cx);
        self.watch.take();
        self.tail.clear();
        self.live_process = None;
        self.pending = true;
        if self.draft.read(cx).content() == draft.content {
            self.draft
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.status.clear();
        cx.notify();
        self.connect_prompt((draft, message_id), window, cx);
    }

    fn connect_prompt(
        &self,
        (draft, message_id): (PromptDraft, String),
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
        let package = draft.skill.clone();
        let mut selection = self.selector_selection();
        selection.connect_response_style = crate::display_preferences::Display::current(cx)
            .conversation
            .response_style
            .key()
            .into();
        cx.spawn_in(window, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    api.require_account()?;
                    if let Some(skill) = package {
                        api.prepare_scenario(
                            &skill,
                            &agent,
                            project.as_ref().map(|p| p.path.as_str()),
                        )?;
                    }
                    let (project, item) = api.prepare_conversation(project, session, agent)?;
                    Ok::<_, String>((api.connect((&project, &item), &selection), item, project))
                })
                .await;
            let _ = view.update_in(cx, |this, window, cx| {
                this.finish_connect((result, draft, message_id), window, cx);
            });
        })
        .detach();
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
                self.bind_tab(&folder, &item);
                self.selected = Some(item.clone());
                self.reveal_tab(cx);
                self.controls
                    .selections
                    .insert(self.selector_scope(), selection);
                self.project = Some(folder.clone());
                self.rebuild_tree();
                match binding {
                    Ok(conn) => self.prompt((item, folder, conn, draft, message_id), window, cx),
                    Err(message) => self.show_send_error(message),
                }
            }
            Err(message) => self.show_send_error(message),
        }
        cx.notify();
    }

    pub fn observe(&mut self, id: i32, binding: String, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        self.connection = Some(binding.clone());
        if !self.visible {
            return;
        }
        self.watch = Some(cx.spawn(async move |view, cx| loop {
            let client = api.clone();
            let key = binding.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    client.call::<Option<Value>>(
                        "acp_get_session_snapshot",
                        json!({"connectionId":key}),
                    )
                })
                .await;
            let keep = view
                .update(cx, |this, cx| {
                    if !this.active(id) || this.connection.as_ref() != Some(&binding) {
                        return false;
                    }
                    this.apply_snapshot(result, cx)
                })
                .unwrap_or(false);
            if !keep {
                break;
            }
            cx.background_executor()
                .timer(Duration::from_millis(450))
                .await;
        }));
    }

    fn apply_snapshot(
        &mut self,
        result: Result<Option<Value>, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let data = match result {
            Ok(Some(data)) => data,
            other => {
                self.connection = None;
                self.streaming = false;
                self.cards = Default::default();
                self.draw_activity_border = false;
                self.live_process = None;
                if let Err(message) = other {
                    self.status = message;
                }
                self.load_history(false, cx);
                cx.notify();
                return false;
            }
        };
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
        self.sync_selectors(&data);
        self.history.sync_pending(&data, cx);
        let running = matches!(data["status"].as_str(), Some("connecting" | "prompting"));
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
        transcript::sync_process(
            &mut self.live_process,
            crate::process_data::Step::live(&data),
            running,
            None,
            cx,
        );
        self.tail.replace(&data, data["status"] == "prompting", cx);
        self.history.tail_changed();
        self.failure.snapshot(&data);
        if changed && !running {
            self.refresh_sidebar(cx);
        }
        if !running && (changed || !self.busy) {
            self.load_history(false, cx);
        }
        cx.notify();
        running || self.busy || self.cards.waiting()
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
