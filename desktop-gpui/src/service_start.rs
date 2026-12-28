use crate::{
    scenario_content::Skill,
    selector_data::Selection,
    service::{Conversation, Project, Service},
    session_preparation::Lease,
};

pub(crate) struct PromptConnection {
    pub id: String,
    pub baseline: Option<serde_json::Value>,
}

pub(crate) type StartedConversation = (Result<PromptConnection, String>, Conversation, Project);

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
    ) -> Result<StartedConversation, String> {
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
            _ => independent
                .then(|| prepared.as_ref()?.reserve_workspace())
                .flatten(),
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
        let binding = binding.and_then(|id| {
            // 远山的模型回读与发送前游标必须取自同一份新快照，不跨轮缓存。
            let baseline = if item.agent_type == "claude_code" {
                let model = selected_model(&selection).ok_or(MODEL_NOT_CONFIRMED)?;
                Some(self.confirm_prompt_model(&id, model)?)
            } else {
                self.prompt_baseline(&id).ok().flatten()
            };
            Ok(PromptConnection { id, baseline })
        });
        Ok((binding, item, project))
    }

    pub(crate) fn confirm_prompt_model(
        &self,
        connection: &str,
        model: &str,
    ) -> Result<serde_json::Value, String> {
        let confirmed = self.confirmed_model.lock().is_ok_and(|entries| {
            entries
                .iter()
                .any(|(id, current)| id == connection && current == model)
        });
        if confirmed {
            let snapshot = self.prompt_model_snapshot(connection)?;
            if matches_model(&snapshot, connection, model) {
                return Ok(snapshot);
            }
        }
        // 旧服务的初始选中值可能只来自进程环境。首次发送仍需远山实际执行模型切换。
        self.write_selector(connection, ("model", model))
            .map_err(model_confirmation_error)?;
        let snapshot = self.prompt_model_snapshot(connection)?;
        if !self.confirm_model_write(&snapshot, (connection, "claude_code"), model) {
            eprintln!("远山发送前模型回读不一致，已阻止发送");
            return Err(MODEL_NOT_CONFIRMED.into());
        }
        Ok(snapshot)
    }

    fn prompt_model_snapshot(&self, connection: &str) -> Result<serde_json::Value, String> {
        self.prompt_baseline(connection)
            .map_err(model_confirmation_error)?
            .ok_or_else(|| "会话已断开，请重新连接后设置".into())
    }

    // 仅记录已写入且成功回读的模型。交替会话时不重复写入，下一轮仍要取新快照核对。
    pub(crate) fn confirm_model_write(
        &self,
        snapshot: &serde_json::Value,
        (connection, agent): (&str, &str),
        model: &str,
    ) -> bool {
        const RECENT_CONNECTIONS: usize = 4;
        if !matches_model(snapshot, connection, model) {
            return false;
        }
        if agent == "claude_code" {
            if let Ok(mut entries) = self.confirmed_model.lock() {
                entries.retain(|(id, _)| id != connection);
                entries.push_front((connection.to_owned(), model.to_owned()));
                entries.truncate(RECENT_CONNECTIONS);
            }
        }
        true
    }

    pub(crate) fn forget_model(&self, connection: Option<&str>) {
        if let Ok(mut entries) = self.confirmed_model.lock() {
            entries.retain(|(id, _)| connection.is_some_and(|current| current != id));
        }
    }
}

fn matches_model(snapshot: &serde_json::Value, connection: &str, model: &str) -> bool {
    snapshot["config_stale"] != true
        && snapshot["connection_id"]
            .as_str()
            .is_none_or(|id| id == connection)
        && crate::selector_compat::current(&snapshot["config_options"], ("model", model))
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
