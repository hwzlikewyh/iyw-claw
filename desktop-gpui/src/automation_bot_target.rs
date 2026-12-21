use super::*;
const MISSING: &str = "请重新选择可用的话题和 Bot";

fn enabled(group: &Value) -> impl Iterator<Item = &Value> {
    group["members"].as_array().into_iter().flatten().map(|m| &m["bot"]).filter(|b| b["enabled"] == true)
}
fn topics(group: &Value) -> impl Iterator<Item = &Value> {
    group["topics"].as_array().into_iter().flatten()
}
fn initial(mut rows: impl Iterator<Item = i32>) -> i32 {
    match (rows.next(), rows.next()) {
        (Some(id), None) => id,
        _ => 0,
    }
}
impl Editor {
    pub(super) fn load_targets(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        cx.spawn(async move |owner, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { api.call::<Vec<Value>>("list_bot_groups", json!({})) })
                .await;
            let _ = owner.update(cx, |s, cx| {
                match result {
                    Ok(groups) => {
                        s.groups = groups
                            .into_iter()
                            .filter(|g| {
                                g["conversationId"].is_null()
                                    && g["members"]
                                        .as_array()
                                        .is_some_and(|ms| ms.iter().any(|m| m["bot"]["avatar"].is_number()))
                            })
                            .collect()
                    }
                    Err(error) => {
                        if s.target.is_some() {
                            s.error = Some(error)
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn pick_target(&mut self, key: &str, value: &str) {
        let id = value.parse::<i32>().unwrap_or_default();
        if key == "groupId" {
            self.target = self.groups.iter().find(|g| g["id"] == id).map(|g| {
                json!({
                    "groupId":id,"topicId":initial(topics(g).map(super::id)),
                    "botId":initial(enabled(g).map(super::id))
                })
            });
        } else if let Some(target) = &mut self.target {
            target[key] = json!(id);
        }
    }
    fn group(&self) -> Option<&Value> {
        let target = self.target.as_ref()?;
        self.groups.iter().find(|g| g["id"] == target["groupId"])
    }
    pub(super) fn bot_agent(&self) -> Option<&str> {
        let target = self.target.as_ref()?;
        let group = self.group()?;
        if !topics(group).any(|t| t["id"] == target["topicId"]) {
            return None;
        }
        enabled(group).find(|b| b["id"] == target["botId"])?["agentType"].as_str()
    }
    pub(super) fn target_picker(&self, cx: &Context<Self>) -> Option<Div> {
        if self.groups.is_empty() && self.target.is_none() {
            return None;
        }
        let mut groups = vec![(String::new(), "独立对话".to_owned())];
        groups
            .extend(self.groups.iter().map(|g| (id(g).to_string(), format!("Bot 群聊 · {}", s(g, "name")))));
        let key = self.target.as_ref().map(|v| v["groupId"].to_string()).unwrap_or_default();
        let mut view = v_flex().gap_2().child(self.selector(("groupId", "Bot 群聊"), (&key, groups), cx));
        let Some(target) = &self.target else { return Some(view) };
        let Some(group) = self.group() else { return Some(view.child(MISSING)) };
        let names = topics(group).map(|t| (id(t).to_string(), s(t, "title").to_owned())).collect();
        let people = enabled(group)
            .map(|b| {
                let face = crate::bot_groups::avatar::face(b["avatar"].as_u64().map(|v| v as usize));
                (id(b).to_string(), format!("{face} @{}", s(b, "name")))
            })
            .collect();
        for (key, title, options) in [("topicId", "话题", names), ("botId", "回复人", people)] {
            let current = target[key].as_i64().filter(|n| *n > 0).map(|n| n.to_string()).unwrap_or_default();
            view = view.child(self.selector((key, title), (&current, options), cx));
        }
        let hint = if self.bot_agent().is_some() {
            "所选 Bot 将使用自己的工作区和模型，在此话题中回复。"
        } else {
            MISSING
        };
        Some(view.child(div().text_xs().text_color(Colors::get(cx).muted_fg).child(hint)))
    }
}
