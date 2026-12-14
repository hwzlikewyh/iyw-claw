use rmcp::ErrorData;

use super::authority::SessionContext;
use crate::acp::capability_policy::{runtime_enforcer, Capability};

pub(super) async fn require_call(authority: &SessionContext) -> Result<(), ErrorData> {
    let enforcer = runtime_enforcer().map_err(|error| {
        tracing::error!(
            connection_id = authority.connection_id(),
            agent = %authority.agent_type(),
            error = %error,
            "[capability-policy] Built-in MCP policy is unavailable"
        );
        ErrorData::internal_error(
            "MCP capability policy is unavailable",
            serde_json::to_value(error).ok(),
        )
    })?;
    enforcer
        .require_existing_agent_for_conversation(
            authority.agent_type(),
            authority.conversation_id(),
            Capability::Mcp,
            true,
        )
        .await
        .map_err(|error| {
            tracing::warn!(
                connection_id = authority.connection_id(),
                agent = %authority.agent_type(),
                denial_code = error.detail.as_deref().unwrap_or("remote_policy_denied"),
                "[capability-policy] New built-in MCP call denied before dispatch"
            );
            ErrorData::invalid_request(
                "MCP capability is disabled",
                serde_json::to_value(error).ok(),
            )
        })
}
