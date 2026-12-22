use sacp::{schema::RequestPermissionResponse, Responder};

use super::{save_delivered, PendingWrite, PermissionRuntime, QueuedPermission, SessionState};
use crate::acp::permission_queue::PermissionResponder;
use crate::acp::types::PermissionOptionInfo;
use crate::db::service::automation_run_service;

impl PermissionRuntime<'_> {
    pub(crate) async fn automation_turn(&self) -> Option<i64> {
        let state = self.state.read().await;
        let turn = state.turn_generation;
        if state.owner_window_label == "automation" {
            return Some(turn);
        }
        state.bot_capabilities?;
        let db = state.permission_history_db.clone()?;
        let connection_id = state.connection_id.clone();
        let message_id = state.pending_user_message.as_ref()?.message_id.clone();
        drop(state);

        match automation_run_service::is_running_bot_task(&db, &connection_id, &message_id).await {
            Ok(scheduled) => scheduled.then_some(turn),
            Err(error) => {
                tracing::warn!(connection_id, %error, "[ACP] cannot verify scheduled Bot task");
                None
            }
        }
    }

    pub(super) async fn answer_automation(
        &self,
        turn: i64,
        responder: Responder<RequestPermissionResponse>,
        card: &QueuedPermission,
    ) {
        // 和手动审批按相同顺序加锁，直接应答，不产生待审批卡片或队列深度事件。
        let record = {
            let mut queue = self.permissions.lock().await;
            let state = self.state.read().await;
            let connection_id = &state.connection_id;
            let request_id = &card.request_id;
            let cancelled = queue.take_cancellation(card) || state.turn_generation != turn;
            let selected = match allow_once(&state, card, cancelled) {
                Ok(selected) => selected,
                Err(reason) => {
                    let delivery_failed = responder.respond_cancelled();
                    tracing::info!(
                        connection_id,
                        request_id,
                        reason,
                        delivery_failed,
                        "[ACP] automation permission cancelled"
                    );
                    return;
                }
            };
            let tool = card.tool_call["kind"].as_str().unwrap_or("unknown");
            if responder.respond_selected(selected.option_id.clone()) {
                tracing::warn!(
                    connection_id,
                    request_id,
                    tool,
                    "[ACP] automation permission response delivery failed"
                );
                return;
            }
            tracing::info!(
                connection_id,
                request_id,
                tool,
                option_kind = selected.kind,
                "[ACP] automation permission granted"
            );
            PendingWrite::for_option(&state, (request_id, tool), selected)
        };
        save_delivered(record, &card.request_id).await;
    }
}

fn allow_once<'a>(
    state: &SessionState,
    card: &'a QueuedPermission,
    cancelled: bool,
) -> Result<&'a PermissionOptionInfo, &'static str> {
    if cancelled || !state.turn_in_flight || state.turn_completion_pending {
        return Err("inactive_turn");
    }
    // 外部登录回执也使用 allow_once，不能代替用户声称已完成登录。
    if card.tool_call["toolCallId"]
        .as_str()
        .is_some_and(|id| id.starts_with("mcp-elicitation-"))
    {
        return Err("external_authorization");
    }
    check_automation_tool_mode(
        state.current_mode.as_deref(),
        card.tool_call["kind"].as_str(),
    )?;
    card.options
        .iter()
        .find(|option| option.kind == "allow_once" && !option.option_id.trim().is_empty())
        .ok_or("no_single_use_option")
}

pub(crate) fn check_automation_tool_mode(
    mode: Option<&str>,
    kind: Option<&str>,
) -> Result<(), &'static str> {
    match mode {
        Some("dontAsk") => Err("preapproved_only"),
        Some("read-only" | "plan") if !matches!(kind, Some("read" | "search")) => {
            Err("restricted_mode")
        }
        _ => Ok(()),
    }
}
