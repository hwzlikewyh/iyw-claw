use super::*;
use crate::{attachment::Attachment, selector_data::Selection};
const ATTACHMENTS: usize = 16;
const MAX_REQUEST: usize = 16 * 1024 * 1024;
const OPTIONS: &[&str] = &[
    "model",
    "collaboration_mode",
    "context_window",
    "compaction_threshold",
    "reasoning_effort",
    "effort",
    "thought_level",
    "fast-mode",
    "fast",
    "fast_mode",
    "__iyw_response_style",
];

pub(super) struct Outgoing {
    draft: InputContent,
    client: String,
    rounds: Option<usize>,
    pub(super) pending: bool,
}
impl Workspace {
    pub(crate) fn route_bot(
        &mut self,
        content: &InputContent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !content.text().contains('@') {
            return false;
        }
        let result = self.addressed(content);
        match result {
            Ok(None) => return false,
            Ok(Some((topic, ids))) => self.submit_bot((topic, ids), w, cx),
            Err(error) => {
                self.bots.error = Some(error);
                cx.notify();
            }
        }
        true
    }
    fn addressed(&self, content: &InputContent) -> Result<Option<(i32, Vec<i32>)>, String> {
        if self.bots.saving {
            return Err("正在更新 Bot 成员，请稍后发送。".into());
        }
        let text = plain(content);
        let id = self.tab_id();
        if id.is_some() && !self.bots.checked && text.contains('@') {
            return Err("尚未确认 Bot 成员，请刷新后重试。".into());
        }
        let members = self.bots.joined.as_ref().map(Group::profiles).unwrap_or_default();
        let ids = mentions::recipients(&text, &members)?;
        if let Some(old) = self.bots.recipients.get(&id) {
            for b in old {
                if !ids.contains(&b.id)
                    || !members.iter().any(|m| m.id == b.id && m.name == b.name && m.enabled)
                {
                    return Err("Bot 成员已变化，请删除原点名并重新选择。".into());
                }
            }
        }
        if ids.is_empty() {
            return Ok(None);
        }
        let topic = self.bots.chat.topic.ok_or("未找到对话关联的话题")?;
        Ok(Some((topic, ids)))
    }
    pub(super) fn bot_selection(&self, topic: i32, bot: &Profile) -> Selection {
        self.bots.preferences.get(&(topic, bot.id, bot.agent_type.clone())).cloned().unwrap_or_else(|| {
            let scope = (bot.agent_type.clone(), None);
            let choice = self.controls.selection(&scope, None);
            match bot.model_id.as_deref().filter(|id| !id.is_empty()) {
                Some(id) => self.controls.model_choice(&scope, id, choice),
                None => choice,
            }
        })
    }
    fn preference(&self, topic: i32, bot: &Profile) -> Value {
        let mut selected = self.bot_selection(topic, bot);
        selected.values.retain(|key, value| OPTIONS.contains(&key.as_str()) && !value.is_empty());
        json!({"botId":bot.id,"agentType":bot.agent_type,"modeId":selected.mode,"configValues":selected.values})
    }
    pub(crate) fn bot_input(&self, topic: i32) -> Option<Entity<TextareaState>> {
        if self.bots.chat.topic == Some(topic) {
            Some(self.draft.clone())
        } else {
            self.bots.inputs.get(&topic).cloned()
        }
    }
    pub(super) fn submit_bot(
        &mut self,
        (topic, ids): (i32, Vec<i32>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(api) = self.api.clone() else { return };
        if self.dialog_count > 0 || self.uploading || self.bots.saving || self.bots.outgoing.get(&topic).is_some_and(|o| o.pending) {
            return;
        }
        let Some(input) = self.bot_input(topic) else {
            return;
        };
        let field = input.read(cx);
        if field.is_composing() || !field.is_editable() { return; }
        let draft = field.content();
        if self.displayed_topic() == Some(topic) && (!self.bots.room.ready || self.bots.room.running()
            || draft.text().trim().is_empty() && draft.tokens().is_empty()) { return; }
        let rounds = self.bots.thread(topic).and_then(|t| t.rounds);
        let client = self
            .bots
            .outgoing
            .get(&topic)
            .filter(|o| o.draft == draft && o.rounds == rounds)
            .map(|o| o.client.clone())
            .unwrap_or_else(|| format!("bot-user-{}", uuid::Uuid::new_v4()));
        let mut request = match self.request_bot((topic, &ids), &draft) {
            Ok(request) => request,
            Err(error) => {
                self.bots.error = Some(error);
                cx.notify();
                return;
            }
        };
        request["clientMessageId"] = client.clone().into();
        self.bots.outgoing.insert(topic, Outgoing { draft, client, rounds, pending: true });
        self.bots.error = None;
        let epoch = self.epoch;
        let chat = self.tab_id();
        let account = self.home.account.chat_account();
        cx.spawn_in(w, async move |owner, cx| {
            let result = cx.background_executor().spawn(async move { start(api, request, account) }).await;
            let _ = owner.update_in(cx, |s, w, cx| {
                s.finish_bot((topic, epoch, chat, result), w, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn request_bot(&mut self, (topic, ids): (i32, &[i32]), draft: &InputContent) -> Result<Value, String> {
        let thread = self.bots.thread(topic).ok_or("话题已切换")?;
        if !thread.ready {
            return Err("请等待群聊加载完成后再发送。".into());
        }
        if thread.running() {
            return Err("请等待 Bot 回复完成，或先停止当前任务。".into());
        }
        let rounds = thread.rounds;
        let group = self.bots.group(topic).ok_or("群聊已变化，请刷新后重试。")?;
        let mut text = plain(draft);
        if let Some(rounds) = rounds {
            let count = group.participants(draft)?;
            if rounds > discussion::limit(count) {
                return Err(discussion::warning(count).into());
            }
        }
        if text.trim().is_empty() && !draft.tokens().is_empty() {
            text = "已发送附件".into();
        }
        if text.trim().is_empty() {
            return Err("请输入群消息内容。".into());
        }
        let preferences: Vec<_> = group
            .members
            .iter()
            .map(|m| &m.bot)
            .filter(|b| b.enabled && (group.conversation_id.is_none() || ids.contains(&b.id)))
            .map(|b| self.preference(topic, b))
            .collect();
        if preferences.is_empty() {
            return Err("请先加入已启用的 Bot。".into());
        }
        let mut blocks = Vec::new();
        for token in draft.tokens() {
            if let Some(field) = crate::scenario_content::Variable::from_token(token.token()) {
                if field.required && field.value(token.token()).trim().is_empty() {
                    return Err(format!("请填写{}", field.label));
                }
                continue;
            }
            let file = Attachment::read(token.token())
                .ok_or("群聊仅支持直接附加图片和文件内容，请移除其他引用或场景。")?;
            let payload =
                self.attachments.get(&file.id).ok_or("群聊不支持仅本地路径的引用，请直接附加文件内容。")?;
            if payload["type"] == "text" {
                return Err("群聊不支持文件链接，请直接添加文件内容。".into());
            }
            blocks.push((**payload).clone());
        }
        if blocks.len() > ATTACHMENTS {
            return Err("群消息最多可添加 16 个附件。".into());
        }
        let mut request = json!({"topicId":topic,"conversationId":group.conversation_id,
            "preferences":preferences,"content":text.trim(),"attachments":blocks});
        if let Some(rounds) = rounds {
            request["rounds"] = rounds.into();
        }
        Ok(request)
    }
    fn finish_bot(
        &mut self,
        (topic, epoch, chat, result): (i32, u64, Option<i32>, Result<Value, String>),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut out) = self.bots.outgoing.remove(&topic) else {
            return;
        };
        let same = self.epoch == epoch && chat == self.tab_id();
        if let Err(error) = result {
            out.pending = false;
            self.bots.outgoing.insert(topic, out);
            eprintln!("Bot 群消息提交未确认，话题={topic}");
            if self.displayed_topic() == Some(topic) || self.bots.chat.topic == Some(topic) {
                self.bots.error = Some(error)
            }
            self.read_thread(topic, cx);
            return;
        }
        if let Some(thread) = self.bots.thread(topic) {
            thread.rounds = None;
        }
        if let Some(input) = self.bot_input(topic).filter(|_| same || self.bots.inputs.contains_key(&topic)) {
            if input.read(cx).content() == out.draft {
                if input == self.draft {
                    self.set_draft_content("", w, cx);
                } else {
                    input.update(cx, |f, cx| f.set_value("", w, cx));
                }
                self.retain_attachment_payloads(cx);
            }
        } else if let Some(id) = chat.filter(|_| !self.bots.inputs.contains_key(&topic)) {
            if self.drafts.get(&id) == Some(&out.draft) {
                self.tabs.forget_position(Some(id));
                self.drafts.remove(&id);
            }
        }
        self.read_thread(topic, cx);
    }
}
pub(super) fn plain(input: &InputContent) -> String {
    let mut text = String::new();
    let mut cursor = 0;
    for token in input.tokens() {
        let range = token.range();
        text.push_str(&input.text()[cursor..range.start]);
        if let Some(field) = crate::scenario_content::Variable::from_token(token.token()) {
            text.push_str(field.value(token.token()));
        } else {
            text.push(' ');
        }
        cursor = range.end;
    }
    text.push_str(&input.text()[cursor..]);
    text
}
pub(super) fn start(api: Service, mut request: Value, account: crate::account_sidebar::ChatAccount) -> Result<Value, String> {
    account.verify(&api)?;
    // 旧服务反序列化时会忽略新增字段，必须在上传附件和创建运行前拦截。
    if !request["rounds"].is_null() || !request["replayFrom"].is_null() {
        let health: Value=api.call("health",json!({}))?;
        let version=health["version"].as_str().and_then(|v|semver::Version::parse(v).ok());
        if version.is_none_or(|v|v<semver::Version::new(0,1,438)){
            return Err("多轮讨论和重发需要 0.1.438 或更新的后台，消息未发送。".into());
        }
    }
    let mut blocks = Vec::new();
    if let Some(files) = request["attachments"].as_array_mut() {
        for file in files.drain(..) {
            let mut file = file;
            if file["type"] == "image" {
                file["uri"] = Value::Null;
            }
            blocks.push(file);
        }
    }
    request["attachments"] = crate::attachment::wire_blocks(&api, blocks)?.into();
    let args = json!({"input":request});
    if serde_json::to_vec(&args).map_err(|e| e.to_string())?.len() > MAX_REQUEST {
        return Err("群消息超过 16 MiB，请减小附件后重试。".into());
    }
    let args_topic = args["input"]["topicId"].clone();
    let run: Value = api.call("bot_group_start_run", args)?;
    if run["topicId"] != args_topic {
        return Err("无法确认消息归属，请刷新。".into());
    }
    Ok(run)
}
