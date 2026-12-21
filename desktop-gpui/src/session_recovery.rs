use crate::{
    selector_data::Selection,
    service::{Conversation, Project, Service},
    workspace::Workspace,
};
use gpui_kit::*;
use serde_json::{json, Value};

impl Service {
    pub(crate) fn resume_binding(
        &self,
        target: (&Project, &Conversation),
        old: &str,
        choice: &Selection,
    ) -> Result<String, String> {
        let (project, current) = target;
        let page = self.history(current.id, (Some(0), true))?;
        let chat: Conversation = serde_json::from_value(page["summary"].clone())
            .map_err(|_| "读取原会话信息失败".to_owned())?;
        if chat.id != current.id || chat.folder_id != project.id || chat.agent_type != current.agent_type
            || chat.external_id.as_deref().unwrap_or("").is_empty() {
            return Err("尚未取得原会话的恢复信息，请稍后重试。".into());
        }
        if self.find(&chat)?.as_deref() == Some(old) {
            let result: Value = self.call("acp_disconnect_for_replacement_detailed", json!({"connectionId":old}))?;
            if result["replaced"] != true && result["reason"] != "already_absent" {
                return Err("当前会话仍在工作，请等本轮结束后再试。".into());
            }
        }
        self.connect((project, &chat, false), choice)
    }
}

impl Workspace {
    pub(crate) fn recover_setting(
        &mut self,
        old: String,
        (mut choice, key, value): (Selection, String, String),
        cx: &mut Context<Self>,
    ) {
        let (Some(project), Some(chat)) = (self.project.clone(), self.selected.clone()) else { return };
        let epoch = self.epoch;
        let scope = self.selector_scope();
        let previous = old.clone();
        let apply = (choice.clone(), key.clone(), value.clone());
        self.controls.saving = Some(scope.clone());
        self.run(cx, move |api| {
            let binding = api.resume_binding((&project, &chat), &previous, &apply.0)?;
            let snapshot = api.set_selector((&binding, &chat.agent_type), (&apply.1, &apply.2))?;
            Ok((binding, snapshot))
        }, move |s, result, cx| {
            if s.epoch != epoch || s.selector_scope() != scope { return; }
            s.controls.saving = None;
            s.controls.requested_model = None;
            let queued = s.controls.queued_model.take();
            if s.connection.as_deref().is_some_and(|id| id != old) { return; }
            match result {
                Ok((binding, snapshot)) => {
                    choice.dirty = false;
                    s.controls.save(&scope, choice, &key);
                    s.controls.awaiting.insert(scope.clone(), (key, value));
                    if snapshot["config_options"].is_array() {
                        s.controls.live_options.insert(scope.clone(), snapshot["config_options"].clone());
                    }
                    if let Some(id) = scope.1 { s.observe(id, binding, cx); }
                    s.controls.error = None;
                }
                Err(error) => s.controls.error = Some(crate::request_error::setting_error(&error)),
            }
            if let Some(next) = queued { s.set_selector("model".into(), next, cx); }
        });
    }
}
