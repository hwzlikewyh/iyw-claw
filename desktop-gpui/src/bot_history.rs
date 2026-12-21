use super::*;
impl Workspace {
    pub(super) fn read_thread(&mut self, topic: i32, cx: &mut Context<Self>) {
        let Some(thread) = self.bots.thread(topic) else {
            return;
        };
        if thread.loading {
            thread.dirty = true;
            return;
        }
        thread.loading = true;
        let sequence = uuid::Uuid::new_v4();
        thread.request = Some(sequence);
        let generation = self.bots.generation;
        self.run(
            cx,
            move |api| {
                let params = json!({"topicId":topic});
                let runs: Vec<Value> = api.call("bot_group_get_run_history", params.clone())?;
                let messages: Vec<Message> = api.call("list_bot_group_messages", params)?;
                if messages.iter().any(|m| m.topic_id != topic) || runs.iter().any(|r| r["topicId"] != topic)
                {
                    return Err("话题已变化，请刷新后重试".into());
                }
                Ok((messages, runs))
            },
            move |s, result, cx| {
                if generation != s.bots.generation {
                    return;
                }
                let is_room = s.displayed_topic() == Some(topic);
                let Some(thread) = s.bots.thread(topic) else {
                    return;
                };
                if thread.request != Some(sequence) {
                    return;
                }
                thread.loading = false;
                let again = std::mem::take(&mut thread.dirty);
                match result {
                    Ok((messages, runs)) => {
                        thread.ready = true;
                        if is_room && thread.runs != runs {
                            if let Some(layout) = &thread.layout {
                                layout.remeasure_items(0..thread.messages.len());
                            }
                        }
                        thread.runs = runs;
                        thread.error = None;
                        if thread.messages != messages {
                            if is_room {
                                let state = thread.layout.get_or_insert_with(|| {
                                    let layout = ListState::new(0, ListAlignment::Top, px(800.));
                                    layout.set_follow_mode(FollowMode::Tail);
                                    layout
                                });
                                let old = thread.messages.len();
                                let prefix =
                                    thread.messages.iter().zip(&messages).take_while(|(a, b)| a == b).count();
                                state.splice(prefix..old, messages.len() - prefix);
                                if prefix > 0 {
                                    state.remeasure_items(prefix - 1..prefix);
                                }
                                if messages.last().is_some_and(|m| m.sender_kind == "user") {
                                    state.set_follow_mode(FollowMode::Tail);
                                }
                            }
                            thread.messages = messages;
                            s.history.layout.remeasure_items(0..s.history.len() + 2);
                        }
                    }
                    Err(message) => {
                        thread.ready = false;
                        thread.error = Some(message);
                    }
                }
                s.poll_bot_cards(cx);
                if again {
                    s.read_thread(topic, cx)
                }
            },
        );
    }
}

pub(super) struct Catalog {
    pub(super) profiles: Vec<Profile>,
    pub(super) groups: Vec<Group>,
    pub(super) joined: Option<Group>,
}
impl Catalog {
    pub(super) fn load(api: Service, id: Option<i32>) -> Result<Self, String> {
        let profiles = api.call("list_bot_profiles", json!({}))?;
        let mut groups: Vec<Group> = api.call("list_bot_groups", json!({}))?;
        groups.retain(|g| g.conversation_id.is_none());
        let joined: Option<Group> = match id {
            Some(id) => api.call("get_conversation_bot_group", json!({"conversationId":id}))?,
            None => None,
        };
        if joined.as_ref().is_some_and(|g| g.conversation_id != id) {
            return Err("Bot 对话归属发生变化，请重新加载。".into());
        }
        Ok(Self { profiles, groups, joined })
    }
}
