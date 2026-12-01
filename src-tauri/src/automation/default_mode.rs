use serde_json::Value;

use crate::models::{AgentType, AutomationDraft};

pub fn enforce_automatic_mode(mut draft: AutomationDraft) -> AutomationDraft {
    let Ok(agent) = serde_json::from_value::<AgentType>(Value::String(draft.agent_type.clone()))
    else {
        tracing::warn!(
            agent_type = %draft.agent_type,
            "[automation] cannot resolve automatic mode for unknown agent"
        );
        return draft;
    };
    let Some(config) = draft.config.as_object_mut() else {
        return draft;
    };
    let Some(mode_id) = task_permission_mode(agent, config.get("mode_id").and_then(Value::as_str))
        .or_else(|| automatic_mode_id(agent))
    else {
        return draft;
    };
    config.insert("mode_id".to_string(), Value::String(mode_id.to_string()));
    tracing::info!(
        agent_type = %draft.agent_type,
        mode_id,
        "[automation] enforced automatic mode"
    );
    draft
}

pub(crate) fn task_permission_mode(agent: AgentType, saved: Option<&str>) -> Option<&'static str> {
    match (agent, saved) {
        (AgentType::Codex, Some("read-only")) => Some("read-only"),
        (AgentType::Codex, _) => Some("agent"),
        (AgentType::ClaudeCode | AgentType::CodeBuddy | AgentType::Grok, Some("plan")) => {
            Some("plan")
        }
        (AgentType::ClaudeCode, Some("dontAsk")) => Some("dontAsk"),
        (AgentType::ClaudeCode | AgentType::CodeBuddy | AgentType::Grok | AgentType::Gemini, _) => {
            Some("default")
        }
        _ => None,
    }
}

pub(crate) fn draft_permission_mode(agent: AgentType) -> Option<&'static str> {
    match agent {
        AgentType::Codex => Some("read-only"),
        AgentType::ClaudeCode
        | AgentType::CodeBuddy
        | AgentType::Grok
        | AgentType::OpenCode
        | AgentType::Cline => Some("plan"),
        AgentType::Gemini => Some("default"),
        _ => None,
    }
}

fn automatic_mode_id(agent: AgentType) -> Option<&'static str> {
    match agent {
        AgentType::OpenCode => Some("build"),
        AgentType::Cline => Some("act"),
        AgentType::OpenClaw | AgentType::Hermes | AgentType::KimiCode => Some("default"),
        AgentType::Pi => Some("medium"),
        _ => None,
    }
}
