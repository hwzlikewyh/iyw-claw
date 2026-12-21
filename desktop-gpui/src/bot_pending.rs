use super::*;
use crate::workspace_permission::{Cards, Kind};

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct Target {
    topic: i32,
    run: i64,
    step: i64,
    conversation: i64,
    folder: i64,
    pub(crate) connection: String,
}
impl Target {
    fn from_step(topic: i32, run: &Value, step: &Value) -> Option<Self> {
        if !matches!(step["status"].as_str(), Some("running" | "waiting"))
            || run["topicId"] != topic
            || !active(run)
        {
            return None;
        }
        Some(Self {
            topic,
            run: run["id"].as_i64()?,
            step: step["id"].as_i64()?,
            connection: step["connectionId"].as_str()?.to_owned(),
            conversation: step["conversationId"].as_i64()?,
            folder: step["workspace"]["folderId"].as_i64()?,
        })
    }
    fn snapshot(&self, api: &Service) -> Result<Value, String> {
        let mut data: Value = api.call("acp_get_session_snapshot", json!({"connectionId":self.connection}))?;
        if data["connection_id"] != self.connection
            || data["conversation_id"] != self.conversation
            || data["folder_id"] != self.folder
        {
            return Err("成员会话已经切换。".into());
        }
        let mut snapshot = json!({});
        for key in ["pending_permission", "pending_question", "pending_channel_confirmation"] {
            snapshot[key] = data[key].take();
        }
        Ok(snapshot)
    }
    pub(crate) fn verify(&self, api: &Service, kind: Kind, expected: Option<&Value>) -> Result<(), String> {
        let runs: Vec<Value> = api.call("bot_group_get_active_runs", json!({"topicId":self.topic}))?;
        if !targets(self.topic, &runs).iter().any(|(t, _)| t == self) {
            return Err("成员任务已变化。".into());
        }
        let current = self.snapshot(api)?;
        let key = match kind {
            Kind::Permission => "pending_permission",
            Kind::Question => "pending_question",
            Kind::Channel => "pending_channel_confirmation",
        };
        if !current[key].is_object() || current.get(key) != expected {
            return Err("待确认的请求已变化。".into());
        }
        Ok(())
    }
}
fn targets(topic: i32, runs: &[Value]) -> Vec<(Target, String)> {
    let mut result = Vec::new();
    for run in runs.iter().filter(|r| active(r)) {
        for step in run["steps"].as_array().into_iter().flatten() {
            if let Some(target) = Target::from_step(topic, run, step) {
                result.push((target, step["bot"]["name"].as_str().unwrap_or("Bot").to_owned()));
            }
        }
    }
    result
}
impl Workspace {
    fn current_steps(&self) -> Vec<(Target, String)> {
        let thread = match self.displayed_topic() {
            Some(_) => &self.bots.room,
            None if self.page_view.is_none() => &self.bots.chat,
            _ => return Vec::new(),
        };
        thread.topic.map(|id| targets(id, &thread.runs)).unwrap_or_default()
    }
    pub(super) fn poll_bot_cards(&mut self, cx: &mut Context<Self>) {
        if !self.visible || self.bots.polling {
            return;
        }
        let steps = self.current_steps();
        self.bots.cards.retain(|t, _| steps.iter().any(|(current, _)| current == t));
        if steps.is_empty() {
            return;
        }
        let Some(api) = self.api.clone() else { return };
        self.bots.polling = true;
        let account = self.controls.epoch;
        cx.spawn(async move |owner, cx| {
            let snapshots = cx
                .background_executor()
                .spawn(async move {
                    steps
                        .into_iter()
                        .map(|(t, _)| {
                            let data = t.snapshot(&api);
                            (t, data)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = owner.update(cx, |s, cx| {
                if account != s.controls.epoch {
                    return;
                }
                s.bots.polling = false;
                let current = s.current_steps();
                for (target, result) in snapshots {
                    if !current.iter().any(|(t, _)| t == &target) {
                        continue;
                    }
                    let Ok(data) = result else { continue };
                    let cards = s
                        .bots
                        .cards
                        .entry(target.clone())
                        .or_insert_with(|| Cards { target: Some(target), ..Default::default() });
                    let before = cards.waiting();
                    cards.sync(&data);
                    if before || cards.waiting() {
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }
    pub(crate) fn bot_pending(&self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut view = v_flex().id("bot-pending").max_h(relative(0.5)).min_h_0().overflow_y_scroll();
        for (target, name) in self.current_steps() {
            let Some(cards) = self.bots.cards.get(&target).filter(|c| c.waiting()) else { continue };
            view = view.child(
                v_flex()
                    .id(("bot-step", target.step as usize))
                    .gap_1()
                    .child(div().text_sm().child(format!("{name} 正在等待确认")))
                    .child(self.pending_for(cards, w, cx)),
            );
        }
        view.into_any_element()
    }
}
