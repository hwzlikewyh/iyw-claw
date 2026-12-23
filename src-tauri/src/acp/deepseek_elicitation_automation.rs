use sacp::schema::{CreateElicitationResponse, ElicitationAcceptAction, ElicitationAction};
use serde_json::Value;

use super::{decline_response, lifecycle::ElicitationLease};
use crate::acp::permission_runtime::{check_automation_tool_mode, PermissionRuntime};
use crate::acp::runtime_host_router::RuntimeSessionRoute;
use crate::models::AgentType;

// Core 的工具确认没有表单字段。远端服务器不能声明该保留类型。
pub(super) fn core_tool_approval(request: &Value) -> Option<&'static str> {
    let meta = request.get("_meta")?;
    if request.get("mode")?.as_str()? != "form"
        || meta.get("codex_approval_kind")?.as_str()? != "mcp_tool_call"
        || meta.get("tool_name")?.as_str()?.is_empty()
        || request.pointer("/requestedSchema/type")?.as_str()? != "object"
        || !request
            .pointer("/requestedSchema/properties")?
            .as_object()?
            .is_empty()
        || [
            "codex_requires_user_input",
            "codex_strict_auto_review",
            "codex_sensitive_action",
        ]
        .iter()
        .any(|key| {
            meta.get(*key)
                .is_some_and(|value| value != &Value::Bool(false))
        })
    {
        return None;
    }
    if meta
        .pointer("/tool_annotations/readOnlyHint")
        .and_then(Value::as_bool)
        == Some(true)
    {
        Some("read")
    } else {
        Some("other")
    }
}

pub(super) async fn decision(
    route: &RuntimeSessionRoute,
    request: Option<&ElicitationLease>,
    tool_kind: Option<&str>,
) -> Option<CreateElicitationResponse> {
    let permissions = PermissionRuntime::new(&route.state, &route.emitter, &route.permissions);
    let turn = permissions.automation_turn().await?;
    let state = route.state.read().await;
    let result = if request.is_some_and(ElicitationLease::is_cancelled)
        || state.turn_generation != turn
        || !state.turn_in_flight
        || state.turn_completion_pending
    {
        Err("inactive_turn")
    } else if state.agent_type == AgentType::Codex && tool_kind.is_some() {
        check_automation_tool_mode(state.current_mode.as_deref(), tool_kind)
    } else {
        Err("requires_user_input")
    };
    tracing::info!(
        connection_id = %state.connection_id, turn,
        decision = result.err().unwrap_or("allow_once"),
        "[ACP] unattended elicitation resolved"
    );
    Some(match result {
        Ok(()) => CreateElicitationResponse::new(ElicitationAction::Accept(
            ElicitationAcceptAction::new(),
        )),
        Err(_) => decline_response(),
    })
}
