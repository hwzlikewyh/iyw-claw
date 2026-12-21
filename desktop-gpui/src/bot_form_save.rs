use super::*;
impl Form {
    fn request(&self, cx: &App) -> Result<(&'static str, Value), String> {
        let name = self.name.read(cx).value().trim().to_owned();
        if name.is_empty() {
            return Err("请填写名称。".into());
        }
        let detail = self.detail.read(cx).value().trim().to_owned();
        self.check_fields((&name, &detail), cx)?;
        let selected = if matches!(self.mode, Mode::Group(_)) && self.reply == "selected" {
            Some(self.selected.ok_or("请选择回复成员。")?)
        } else {
            None
        };
        let result = match self.mode {
            Mode::Profile(id) => {
                if self.agent.is_empty() {
                    return Err("没有可用的智能体。".into());
                }
                let mut fields = json!({"name":name,"agentType":self.agent,"capabilities":self.capabilities,
                    "description":detail,"persona":self.combined_role(cx).trim()});
                if self.extended {
                    fields["avatar"] = json!(self.avatar);
                    fields["modelId"] = json!(self.model_id);
                }
                if let Some(id) = id {
                    fields["id"] = id.into();
                    fields["enabled"] = self.enabled.into();
                    ("update_bot_profile", fields)
                } else {
                    ("create_bot_profile", fields)
                }
            }
            Mode::Group(None) => {
                if self.picked.is_none() && self.folder.is_none() {
                    return Err("请先添加工作区文件夹。".into());
                }
                if self.members.is_empty() || detail.is_empty() {
                    return Err("请选取成员并填写首个话题。".into());
                }
                (
                    "create_bot_group",
                    json!({"name":name,"folderId":self.folder,"folderPath":self.picked,"botIds":self.members,
                    "replyMode":self.reply,"selectedBotId":selected,"firstTopicTitle":detail}),
                )
            }
            Mode::Group(Some(id)) => (
                "update_bot_group",
                json!({"id":id,"name":name,"replyMode":self.reply,"selectedBotId":selected}),
            ),
            Mode::Topic(id) => ("create_bot_group_topic", json!({"groupId":id,"title":name})),
            _ => return Err("表单已变化。".into()),
        };
        Ok(result)
    }
    pub(super) fn save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Some(owner) = self.owner.upgrade() else { return };
        if owner.read(cx).controls.epoch != self.account {
            self.error = Some("账号已变化，请重新打开。".into());
            cx.notify();
            return;
        }
        if let Mode::Replay(topic, root) = self.mode {
            self.resend((topic,root), w, cx);
            return;
        }
        if let Mode::Options(topic, bot) = self.mode {
            owner.update(cx, |s, cx| {
                s.bots.preferences.insert((topic, bot, self.agent.clone()), self.options.clone());
                cx.notify();
            });
            self.close(w, cx);
            return;
        }
        let Some(api) = owner.read(cx).api.clone() else {
            return;
        };
        let (command, input) = match self.request(cx) {
            Ok(args) => args,
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                return;
            }
        };
        self.saving = true;
        self.error = None;
        cx.spawn_in(w, async move |form, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Value>(command, json!({"input":input})) })
                .await;
            let _ = form.update_in(cx, |f, w, cx| {
                f.saving = false;
                match result {
                    Ok(value) => f.saved(value, w, cx),
                    Err(message) => {
                        eprintln!("Bot 表单保存失败，操作={command}");
                        let lower = message.to_ascii_lowercase();
                        f.error = Some(if lower.contains("folder is unavailable") || lower.contains("folder is removed") {
                            "无法访问工作区，请重新选择可用的文件夹。".to_owned()
                        } else {
                            message
                        });
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    fn saved(&self, value: Value, w: &mut Window, cx: &mut Context<Self>) {
        self.close(w, cx);
        let _ = self.owner.update(cx, |s, cx| {
            if s.controls.epoch != self.account {
                return;
            }
            if let Some(parent) = &self.parent {
                if let Ok(bot) = serde_json::from_value::<Profile>(value.clone()) {
                    let id = bot.id;
                    s.bots.profiles.retain(|b| b.id != id);
                    s.bots.profiles.push(bot);
                    let _ = parent.update(cx, |f, cx| {
                        if f.mode == Mode::Invite {
                            f.name.update(cx, |field, cx| field.set_value(String::new(), w, cx));
                        } else if f.mode == Mode::Group(None) && !f.members.contains(&id) {
                            f.toggle_member(id, cx);
                        }
                    });
                }
            }
            let topic = match self.mode {
                Mode::Group(None) => value["topics"][0]["id"].as_i64(),
                Mode::Topic(_) => value["id"].as_i64(),
                _ => None,
            };
            s.refresh_bots(cx);
            if let Some(id) = topic.and_then(|id| i32::try_from(id).ok()) {
                s.open_bot_topic(id, w, cx);
            }
            cx.notify();
        });
    }
}
