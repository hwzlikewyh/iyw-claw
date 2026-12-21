use crate::{
    scenario_content::Skill,
    selector_data::Selection,
    service::{Conversation, Project, Service},
    session_preparation::Lease,
};

pub(crate) struct StartRequest {
    pub stale_binding: Option<String>,
    pub project: Option<Project>,
    pub session: Option<Conversation>,
    pub agent: String,
    pub skill: Option<Skill>,
    pub draft_directory: Option<crate::conversation_tools::DraftDirectory>,
    pub plugins: Vec<crate::composer_plugin::Plugin>,
    pub selection: Selection,
}

impl Service {
    pub(crate) fn start_conversation(
        &self,
        request: StartRequest,
        prepared: Option<Lease>,
    ) -> Result<(Result<String, String>, Conversation, Project), String> {
        let StartRequest {
            stale_binding,
            project,
            session,
            agent,
            skill,
            plugins,
            selection,
            draft_directory,
        } = request;
        if agent == "claude_code" && selected_model(&selection).is_none() {
            return Err("远山尚未确认模型，请先选择模型。".into());
        }
        if let Some(skill) = skill {
            self.prepare_scenario(&skill, &agent, project.as_ref().map(|p| p.path.as_str()))?;
        }
        let independent = project.is_none() && session.is_none();
        let shared = draft_directory.is_some();
        let directory = match draft_directory {
            Some(draft) if independent => Some(draft.resolve(self)?),
            _ => independent.then(|| prepared.as_ref()?.reserve_workspace()).flatten(),
        };
        let reusable = !shared && prepared.is_some() && (directory.is_some() || !independent);
        let (project, item) = self.prepare_conversation((project, directory), session, agent)?;
        // 新预备会话尚无数据库会话 ID；发送时沿原 acp_prompt 流程正式绑定。
        let permission = plugins.iter().try_for_each(|plugin| {
            plugin.prepare(self, (item.id, &item.agent_type, &project.path))
        });
        let binding = permission.and_then(|_| match stale_binding {
            Some(binding) => self.resume_binding((&project, &item), &binding, &selection),
            None => self.connect((&project, &item, reusable), &selection),
        });
        drop(prepared);
        let binding = binding.and_then(|connection| {
            if item.agent_type == "claude_code" {
                let model = selected_model(&selection).ok_or(MODEL_NOT_CONFIRMED)?;
                self.confirm_prompt_model(&connection, model)?;
            }
            Ok(connection)
        });
        Ok((binding, item, project))
    }

    fn confirm_prompt_model(&self, connection: &str, model: &str) -> Result<(), String> {
        let key = (connection.to_owned(), model.to_owned());
        let confirmed = self
            .confirmed_model
            .lock()
            .is_ok_and(|last| last.as_ref() == Some(&key));
        if confirmed && self.model_matches(connection, model)? {
            return Ok(());
        }
        if let Ok(mut last) = self.confirmed_model.lock() {
            *last = None;
        }
        // 旧服务的初始选中值可能只来自进程环境。首次发送仍需远山实际执行模型切换。
        self.write_selector(connection, ("model", model))
            .map_err(model_confirmation_error)?;
        if !self.model_matches(connection, model)? {
            eprintln!("远山发送前模型回读不一致，已阻止发送");
            return Err(MODEL_NOT_CONFIRMED.into());
        }
        if let Ok(mut last) = self.confirmed_model.lock() {
            *last = Some(key);
        }
        Ok(())
    }

    fn model_matches(&self, connection: &str, model: &str) -> Result<bool, String> {
        let snapshot = self
            .selector_snapshot(connection)
            .map_err(model_confirmation_error)?;
        let option = crate::selector_compat::live_option(&snapshot["config_options"], "model");
        Ok(snapshot["config_stale"] != true
            && option.is_some_and(|opt| opt["kind"]["current_value"] == model))
    }
}

fn selected_model(selection: &Selection) -> Option<&str> {
    selection
        .values
        .get("model")
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
}

const MODEL_NOT_CONFIRMED: &str = "远山未确认所选模型，消息未发送。";

fn model_confirmation_error(error: String) -> String {
    if crate::request_error::connection_error(&error).is_some() {
        return error;
    }
    eprintln!("远山发送前模型确认失败，已阻止发送");
    MODEL_NOT_CONFIRMED.into()
}
