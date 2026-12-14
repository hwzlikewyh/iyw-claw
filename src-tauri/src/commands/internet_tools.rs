//! 仅兼容旧配置与浏览器会话。启动时撤销由应用管理的旧链接，保留原文件。

pub async fn retire_links() {
    let root = super::experts::central_experts_dir();
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let agents = super::managed_skills::supported_skill_agent_types();
    let mut targets = Vec::new();
    for entry in entries.flatten() {
        let id = entry.file_name().to_string_lossy().to_string();
        if !is_internet_tool_skill_id(&id) && !super::office_tools::retired_skill(&id) {
            continue;
        }
        if super::acp::read_market_skill_marker(&entry.path()).is_some() {
            continue;
        }
        if managed_internet_skill_has_owned_link(&id, &agents) {
            targets.extend(agents.iter().map(|agent| (*agent, id.clone(), false)));
        }
    }
    if targets.is_empty() {
        return;
    }
    for result in reconcile_managed_internet_tools(&targets).await {
        if !result.ok {
            tracing::warn!(error = ?result.error, "[skills] retired link cleanup failed");
        }
    }
}

pub(crate) fn is_internet_tool_skill_id(id: &str) -> bool {
    id == "agent-reach" || id == "opencli" || id.starts_with("opencli-")
}

pub(crate) fn managed_internet_skill_ids() -> Vec<String> {
    Vec::new()
}

pub(crate) fn managed_ready_internet_skill_ids() -> Vec<String> {
    Vec::new()
}

pub(crate) fn managed_internet_skill_has_owned_link(
    skill_id: &str,
    agents: &[crate::models::agent::AgentType],
) -> bool {
    crate::commands::experts::managed_expert_has_owned_link(skill_id, agents)
}

pub(crate) async fn reconcile_managed_internet_tools(
    targets: &[(crate::models::agent::AgentType, String, bool)],
) -> Vec<crate::commands::experts::LinkOpResult> {
    crate::commands::experts::reconcile_managed_experts(targets).await
}
