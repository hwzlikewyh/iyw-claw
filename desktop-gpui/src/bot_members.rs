use super::*;
use crate::composer_source_menu::Scope;

impl Workspace {
    pub(crate) fn mention_bot(&mut self, bot: Option<Profile>, w: &mut Window, cx: &mut Context<Self>) {
        let topic = self.displayed_topic();
        let input = topic.and_then(|id| self.bot_input(id)).unwrap_or_else(|| self.draft.clone());
        let name = bot.as_ref().map_or("所有人", |b| &b.name);
        input.update(cx, |f, cx| {
            f.focus(w, cx);
            let mut prefix = "";
            if topic.is_some() {
                let content = f.content();
                let end = content.text().len();
                f.set_selected_range(end..end, cx);
                if content.text().chars().next_back().is_some_and(|c| !c.is_whitespace()) {
                    prefix = " ";
                }
            }
            f.replace(&format!("{prefix}@{name} "), w, cx);
        });
        if topic.is_some() {
            return;
        }
        let Some(bot) = bot else { return };
        let chat = self.tab_id();
        let previous = self.bots.recipients.entry(chat).or_default();
        if !previous.iter().any(|b| b.id == bot.id) {
            previous.push(bot.clone());
        }
        if !self.bots.joined.as_ref().is_some_and(|g| g.contains(bot.id)) {
            self.change_bot((None, bot.id, false), w, cx);
        }
    }
    pub(crate) fn invite_bots(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.bots.saving && !self.pending && !self.busy {
            self.bot_dialog(dialog::Mode::Invite, w, cx);
        }
    }
    pub(super) fn change_bot(
        &mut self,
        (group, bot, remove): (Option<i32>, i32, bool),
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.bots.saving || self.pending || self.busy {
            return;
        }
        if !remove && group.is_none() && self.selected.is_none() {
            self.prepare_bot_chat(bot, w, cx);
            return;
        }
        let (command, input) = match (group, remove) {
            (Some(id), true) => ("remove_bot_group_member", json!({"groupId":id,"botId":bot})),
            (Some(id), false) => ("add_bot_group_member", json!({"groupId":id,"botId":bot})),
            _ => ("add_conversation_bot", json!({"conversationId":self.tab_id(),"botId":bot})),
        };
        self.bots.saving = true;
        self.bots.error = None;
        let scope = Scope::of(self);
        let account = self.controls.epoch;
        self.run(
            cx,
            move |api| api.call::<Group>(command, json!({"input":input})),
            move |s, result, cx| {
                if s.controls.epoch != account {
                    return;
                }
                s.bots.saving = false;
                match result {
                    Ok(group) if group.conversation_id.is_some() && group.conversation_id == s.tab_id() => {
                        s.bots.joined = Some(group);
                    }
                    Ok(_) => {}
                    Err(error) if Scope::of(s) == scope => {
                        eprintln!("Bot 成员更新失败，操作={command}");
                        s.bots.error = Some(error);
                    }
                    Err(_) => {}
                }
                s.refresh_bots(cx);
            },
        );
        cx.notify();
    }
    fn prepare_bot_chat(&mut self, bot: i32, w: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api.clone() else { return };
        let scope = Scope::of(self);
        let project = self.project.clone().filter(|_| scope.path.is_some());
        let directory = self.auxiliary.as_ref().and_then(|p| p.read(cx).draft_directory.clone());
        self.pending = true;
        self.preparation = None;
        let account = self.controls.epoch;
        let identity = self.home.account.chat_account();
        cx.spawn_in(w, async move |owner, cx| {
            let agent = scope.agent.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    identity.verify(&api)?;
                    let path = directory.map(|d| d.resolve(&api)).transpose()?;
                    api.prepare_conversation((project, path), None, agent)
                })
                .await;
            let _ = owner.update_in(cx, |s, w, cx| {
                s.pending = false;
                cx.notify();
                if s.controls.epoch != account || Scope::of(s) != scope {
                    return;
                }
                match result {
                    Ok((folder, chat)) => {
                        if let Some(old) = s.bots.recipients.remove(&None) {
                            s.bots.recipients.insert(Some(chat.id), old);
                        }
                        s.bind_editor_conversation(folder, chat, cx);
                        s.sync_bots(cx);
                        s.change_bot((None, bot, false), w, cx);
                    }
                    Err(error) => {
                        s.bots.error = Some(error.clone());
                        s.status = error
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }
}

impl Workspace {
    pub(super) fn change_reply(
        &mut self,
        (id, mode, bot): (i32, &'static str, Option<i32>),
        cx: &mut Context<Self>,
    ) {
        let Some(topic) = self.displayed_topic() else {
            return;
        };
        let Some(g) = self.bots.group(topic).filter(|g| g.id == id) else {
            return;
        };
        if self.bots.saving
            || self.bots.room.running()
            || self.bots.outgoing.get(&topic).is_some_and(|o| o.pending)
        {
            return;
        }
        if bot.is_some_and(|id| !g.members.iter().any(|m| m.bot.enabled && m.bot.id == id)) {
            return;
        }
        let args = json!({"input":{"id":id,"name":g.name,"replyMode":mode,"selectedBotId":bot}});
        let epoch = self.controls.epoch;
        self.bots.saving = true;
        self.bots.error = None;
        self.run(
            cx,
            move |api| api.call::<Group>("update_bot_group", args),
            move |s, result, cx| {
                if epoch != s.controls.epoch {
                    return;
                }
                s.bots.saving = false;
                match result {
                    Ok(group) if group.id == id => s.accept_group(group, cx),
                    Err(message) if s.displayed_topic() == Some(topic) => {
                        eprintln!("更新群回复人失败，群组={id}");
                        s.bots.error = Some(message)
                    }
                    _ => s.refresh_bots(cx),
                }
            },
        );
        cx.notify();
    }
    pub(super) fn accept_group(&mut self, group: Group, cx: &mut Context<Self>) {
        if let Some(old) = self.bots.groups.iter_mut().find(|g| g.id == group.id) {
            *old = group;
        }
        self.rebuild_tree();
        self.refresh_bots(cx);
        cx.notify();
    }
}

impl Workspace {
    pub(crate) fn automation_topic(&self, target: &Value) -> Option<i32> {
        let topic = i32::try_from(target["topicId"].as_i64()?).ok()?;
        self.bots
            .groups
            .iter()
            .find(|g| target["groupId"] == g.id && g.topics.iter().any(|t| t.id == topic))?;
        Some(topic)
    }
}
