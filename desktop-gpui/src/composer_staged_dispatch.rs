use super::*;
use crate::service::Service;

struct Prepared {
    binding: String,
    ready: bool,
}

// 就绪确认以本次恢复的会话快照为准，旧连接的选择器缓存不能作为发送凭据。
fn verify_session(request: &Followup, binding: &str, data: &Value) -> Result<bool, String> {
    let chat = &request.chat;
    if data["connection_id"] != binding || data["conversation_id"].as_i64().is_some_and(|id| id != i64::from(chat.id))
        || data["is_viewer"] == true || data["config_stale"] == true {
        return Err("会话连接或配置已变化，请重新连接后重试。".into());
    }
    if data["selectors_ready"] != true || data["status"] == "connecting" {
        return Ok(false);
    }
    if data["external_id"].as_str() != chat.external_id.as_deref()
        || !matches!(data["status"].as_str(), Some("connected" | "prompting")) {
        return Err("尚未确认原会话，待发消息已保留。".into());
    }
    let Some(model) = request.selection.values.get("model") else { return Ok(true) };
    let options = &data["config_options"];
    let fixed = data["model_switch_capability"] == "none" && !request.selection.dirty
        && crate::selector_compat::live_option(options, "model").is_none();
    if !fixed && !crate::selector_compat::current(options, ("model", model)) {
        return Err("运行时尚未确认所选模型，请重新选择后重试。".into());
    }
    Ok(true)
}

impl Followup {
    fn prepare(&self, api: &Service, (stale, file): (bool, PathBuf)) -> Result<Prepared, String> {
        if self.retry || matches!(self.account, crate::account_sidebar::ChatAccount::Verify) {
            if path(&api.profile()?, &self.chat) != Some(file) {
                return Err(crate::account_sidebar::ACCOUNT_CHANGED.into());
            }
        } else {
            self.account.verify(api)?;
        }
        let folder = self.folder.as_ref().ok_or("工作目录不可用，待发消息已保留。")?;
        let binding = match self.binding.as_deref().filter(|_| stale) {
            Some(old) => api.resume_binding((folder, &self.chat), old, &self.selection)?,
            None => api.connect((folder, &self.chat, false), &self.selection)?,
        };
        let snapshot = api.selector_snapshot(&binding)?;
        let ready = verify_session(self, &binding, &snapshot)?;
        if ready && self.chat.agent_type == "claude_code" {
            let model = self.selection.values.get("model").ok_or("请先选择远山模型。")?;
            let live = api.confirm_prompt_model(&binding, model)?;
            if !verify_session(self, &binding, &live)? { return Ok(Prepared { binding, ready: false }); }
        }
        Ok(Prepared { binding, ready })
    }
}

impl Workspace {
    pub(super) fn prepare_staged(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = self.selected.clone() else { return };
        let Some(file) = self.staged_path() else { return };
        let selection = self.connect_selection(cx);
        let Some(batch) = self.delivery.staged.get_mut(&chat.id).filter(|b| b.path == file) else { return };
        let Some(head) = batch.items.first_mut() else { return };
        let ticket = uuid::Uuid::new_v4();
        head.phase = Phase::Preparing(ticket);
        let mut request = Followup {
            account: self.home.account.chat_account(),
            chat,
            binding: self.connection.clone(),
            folder: self.project.clone(),
            selection,
            id: head.id.clone(),
            mode: head.mode.clone(),
            behavior: Behavior::Queue,
            retry: head.retry,
        };
        let stale = self.failure.disconnected;
        self.preparation = None;
        self.run(cx, move |api| {
            let outcome = request.prepare(&api, (stale, file));
            if let Ok(prepared) = &outcome { request.binding = Some(prepared.binding.clone()); }
            Ok((request, outcome))
        }, move |s, result, cx| {
            if let Ok((request, outcome)) = result { s.finish_setup((request, ticket), outcome, cx); }
        });
    }

    fn finish_setup(&mut self, (request, ticket): (Followup, uuid::Uuid), result: Result<Prepared, String>, cx: &mut Context<Self>) {
        let chat = request.chat.id;
        if !self.active(chat) { return; }
        let choice = self.selector_selection();
        let changed = self.controls.routes.saving || self.controls.saving.is_some() || self.controls.error.is_some() || self.queue_editing()
            || choice.values != request.selection.values || choice.mode != request.selection.mode;
        let Some(batch) = self.delivery.staged.get_mut(&chat) else { return };
        let Some(head) = batch.items.first_mut().filter(|item| item.id == request.id
            && item.phase == Phase::Preparing(ticket)) else { return };
        if changed || !self.visible || self.page_view.is_some() || self.pending || self.busy || self.fork_pending {
            head.phase = Phase::Ready;
            return;
        }
        let prepared = match result {
            Ok(prepared) => prepared,
            Err(error) => {
                eprintln!("待发消息连接或模型核对失败，会话={chat}");
                batch.block(crate::request_error::sanitize(&error));
                return;
            }
        };
        self.failure.disconnected = false;
        let draft = if prepared.ready {
            batch.timer = None;
            head.phase = Phase::Sending;
            head.retry = true;
            Some(head.draft())
        } else {
            head.phase = Phase::Waiting;
            None
        };
        if !prepared.ready || self.connection.as_deref() != Some(&prepared.binding) || self.watch.is_none() {
            self.snapshot_after = None;
            self.observe(chat, prepared.binding, cx);
        }
        if let Some(draft) = draft {
            let scope = self.selector_scope();
            if let Some(choice) = self.controls.selections.get_mut(&scope) { choice.dirty = false; }
            self.submit_staged(request, draft, cx);
        }
    }

    fn submit_staged(&self, request: Followup, draft: PromptDraft, cx: &mut Context<Self>) {
        let chat = request.chat.id;
        let id = request.id.clone();
        self.run(cx, move |api| request.submit(&api, draft), move |s, result, cx| {
            let Some(batch) = s.delivery.staged.get_mut(&chat) else { return };
            if !batch.items.first().is_some_and(|head| head.id == id && head.phase == Phase::Sending) { return; }
            match result {
                Ok((receipt, _)) => s.ack_staged((chat, &id), receipt, cx),
                Err(error) => {
                    eprintln!("提交待发消息失败，会话={chat}");
                    batch.block(crate::request_error::sanitize(&error));
                }
            }
        });
    }
}
