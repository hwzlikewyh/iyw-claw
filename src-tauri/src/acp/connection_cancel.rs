use std::future::Future;
use std::time::Instant;

use tokio::sync::{mpsc, RwLock};

use super::ConnectionCommand;
use crate::acp::error::AcpError;
use crate::acp::manager::STALLED_PROMPT_CANCEL_GRACE;
use crate::acp::session_state::SessionState;

/// 先拿到容量，再持锁标记当前代并投递。取消请求本身被丢弃时不能留下等待标记。
pub(in crate::acp) async fn request_xinghe(
    sender: &mpsc::Sender<ConnectionCommand>,
    state: &RwLock<SessionState>,
    generation: i64,
) -> Result<bool, AcpError> {
    let permit = sender
        .reserve()
        .await
        .map_err(|_| AcpError::ProcessExited)?;
    let mut current = state.write().await;
    if current.turn_generation != generation || current.turn_completion_pending {
        tracing::debug!(
            connection_id = %current.connection_id,
            generation,
            current_generation = current.turn_generation,
            "[ACP] ignored stale or duplicate cancellation"
        );
        return Ok(false);
    }
    if current.turn_in_flight {
        current.turn_completion_pending = true;
        current.agent_input_notify.notify_one();
    }
    permit.send(ConnectionCommand::Cancel);
    tracing::info!(
        connection_id = %current.connection_id,
        generation,
        active = current.turn_in_flight,
        "[ACP] requested turn cancellation"
    );
    Ok(true)
}

/// 取消未确认时不能将下一条输入交给即将退出的循环。
pub(super) async fn drained<T>(
    response: impl Future<Output = Result<T, sacp::Error>>,
    prompt: &super::PromptLogContext<'_>,
    generation: i64,
) -> bool {
    let connection_id = prompt.connection_id;
    let started = Instant::now();
    let result = tokio::time::timeout(STALLED_PROMPT_CANCEL_GRACE, response).await;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    match result {
        Ok(Ok(_)) => {
            tracing::info!(
                connection_id,
                generation,
                elapsed_ms,
                "[ACP] cancelled prompt drained"
            );
            true
        }
        Ok(Err(error)) => {
            tracing::warn!(
                connection_id,
                generation,
                elapsed_ms,
                error = %super::safe_error_detail(&error.to_string()),
                "[ACP] cancelled prompt returned an error"
            );
            // 星河桥接层中断失败后会退出，不能把错误响应当作复用凭据。
            prompt.agent_type != crate::models::AgentType::Codex
        }
        Err(_) => {
            tracing::error!(
                connection_id,
                generation,
                elapsed_ms,
                "[ACP] cancelled prompt did not drain before reuse deadline; closing connection"
            );
            false
        }
    }
}
