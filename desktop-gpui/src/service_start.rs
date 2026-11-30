use crate::{
    scenario_content::Skill,
    selector_data::Selection,
    service::{Conversation, Project, Service},
    session_preparation::Lease,
};

pub(crate) struct StartRequest {
    pub project: Option<Project>,
    pub session: Option<Conversation>,
    pub agent: String,
    pub skill: Option<Skill>,
    pub plugin: Option<crate::composer_plugin::Plugin>,
    pub selection: Selection,
}

impl Service {
    pub(crate) fn start_conversation(
        &self,
        request: StartRequest,
        prepared: Option<Lease>,
    ) -> Result<(Result<String, String>, Conversation, Project), String> {
        let StartRequest {
            project,
            session,
            agent,
            skill,
            plugin,
            selection,
        } = request;
        self.require_account()?;
        if let Some(skill) = skill {
            self.prepare_scenario(&skill, &agent, project.as_ref().map(|p| p.path.as_str()))?;
        }
        let independent = project.is_none() && session.is_none();
        let directory = independent
            .then(|| prepared.as_ref()?.reserve_workspace())
            .flatten();
        let reusable = prepared.is_some() && (directory.is_some() || !independent);
        let (project, item) = self.prepare_conversation((project, directory), session, agent)?;
        // 新预备会话尚无数据库会话 ID；发送时沿原 acp_prompt 流程正式绑定。
        let permission = plugin.as_ref().map_or(Ok(()), |plugin| {
            plugin.prepare(self, (item.id, &item.agent_type, &project.path))
        });
        let binding =
            permission.and_then(|_| self.connect((&project, &item, reusable), &selection));
        drop(prepared);
        Ok((binding, item, project))
    }
}
