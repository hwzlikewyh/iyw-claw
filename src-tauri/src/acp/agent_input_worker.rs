use std::sync::Arc;
use std::time::Duration;

use crate::acp::agent_input_capabilities::{
    feedback_text, AgentInputCapabilities, NATIVE_PROMPT_REQUIRED_REASON,
};
use crate::acp::agent_input_dispatch::AgentInputRuntime;
use crate::acp::agent_input_worker_dispatch::{dispatch_feedback, dispatch_native, dispatch_next};
use crate::acp::agent_input_worker_force::dispatch_force_batch;
use crate::acp::manager::ConnectionManager;
use crate::acp::session_state::{SessionState, ToolCallStatus};
use crate::acp::types::ConnectionStatus;
use crate::acp::{AgentInputItem, AgentInputStatus};
use crate::db::service::agent_input_outbox_service;
use crate::db::AppDatabase;
use crate::web::event_bridge::EventEmitter;

const OUTBOX_READ_RETRY_DELAY: Duration = Duration::from_secs(1);
pub(super) struct WorkerSnapshot {
    pub(super) conversation_id: i32,
    pub(super) folder_id: i32,
    turn_in_flight: bool,
    turn_completion_pending: bool,
    native_background_blocks_input: bool,
    pub(super) turn_generation: i64,
    launch_finalized: bool,
    launch_ready: tokio::sync::futures::OwnedNotified,
    capabilities: AgentInputCapabilities,
    has_tools: bool,
    has_running_tools: bool,
    pub(super) wake: std::pin::Pin<Box<tokio::sync::futures::OwnedNotified>>,
    pub(super) native_input_boundary: bool,
}

pub(super) struct WorkerContext<'a> {
    pub(super) manager: &'a ConnectionManager,
    pub(super) db: &'a Arc<AppDatabase>,
    pub(super) state: &'a Arc<tokio::sync::RwLock<SessionState>>,
    pub(super) emitter: &'a EventEmitter,
    pub(super) conn_id: &'a str,
}

#[derive(Default)]
struct WorkerTracking {
    boundary: super::input_boundary::NativeBoundary,
    tool_for: Option<String>,
    cancel_requested_for: Option<String>,
    turn_generation: i64,
}

enum PendingWork {
    ForceBatch(Vec<AgentInputItem>),
    Item(AgentInputItem),
}

pub(crate) async fn run(
    runtime: &Arc<AgentInputRuntime>,
    manager: &ConnectionManager,
    conn_id: &str,
) {
    let Some(db) = runtime.db() else {
        return;
    };
    let mut tracking = WorkerTracking::default();
    loop {
        if manager.is_relaunching() {
            tokio::time::sleep(OUTBOX_READ_RETRY_DELAY).await;
            continue;
        }
        let Some((state, emitter)) = open_connection(manager, conn_id).await else {
            return;
        };
        let Some(snapshot) = worker_snapshot(&state).await else {
            return;
        };
        if !snapshot.launch_finalized {
            tokio::select! {
                _ = snapshot.launch_ready => {}
                _ = snapshot.wake => {}
            }
            continue;
        }
        // 取消与结算期间不向旧回合追加，也不为下一条消息提前申请原生回执。
        if snapshot.turn_completion_pending {
            snapshot.wake.await;
            continue;
        }
        let work = match load_work(&db, snapshot.conversation_id, conn_id).await {
            Ok(Some(work)) => work,
            Ok(None) => {
                // Keep the worker alive across an empty read. A submit can race
                // this query; its state-change notification wakes this wait.
                snapshot.wake.await;
                continue;
            }
            Err(()) => {
                tokio::time::sleep(OUTBOX_READ_RETRY_DELAY).await;
                continue;
            }
        };
        // 读取 SQLite 期间回合可能已经中断或切换，不能按旧快照认领新消息。
        if !snapshot.is_current(&state).await {
            continue;
        }
        let context = WorkerContext {
            manager,
            db: &db,
            state: &state,
            emitter: &emitter,
            conn_id,
        };
        match work {
            PendingWork::ForceBatch(items) => {
                tracking
                    .process_force_batch(&context, items, snapshot)
                    .await
            }
            PendingWork::Item(item) => tracking.process(&context, item, snapshot).await,
        }
    }
}

async fn open_connection(
    manager: &ConnectionManager,
    id: &str,
) -> Option<(Arc<tokio::sync::RwLock<SessionState>>, EventEmitter)> {
    let connections = manager.connections.lock().await;
    let connection = connections.get(id)?;
    // 中断超时后旧通道会先关闭。保留未派发的消息，由替换连接恢复。
    (!connection.cmd_tx.is_closed()).then(|| (connection.state.clone(), connection.emitter.clone()))
}

impl WorkerSnapshot {
    async fn is_current(&self, state: &tokio::sync::RwLock<SessionState>) -> bool {
        let current = state.read().await;
        current.turn_generation == self.turn_generation
            && current.turn_in_flight == self.turn_in_flight
            && !current.turn_completion_pending
            && current.conversation_id == Some(self.conversation_id)
            && !matches!(
                current.status,
                ConnectionStatus::Disconnected | ConnectionStatus::Error
            )
    }
}

async fn load_work(
    db: &Arc<AppDatabase>,
    conversation_id: i32,
    conn_id: &str,
) -> Result<Option<PendingWork>, ()> {
    match agent_input_outbox_service::active_force_batch(&db.conn, conversation_id).await {
        Ok(items) if !items.is_empty() => return Ok(Some(PendingWork::ForceBatch(items))),
        Ok(_) => {}
        Err(error) => {
            tracing::error!(connection_id = conn_id, error = %error, "[agent-input] force batch read failed");
            return Err(());
        }
    }
    match agent_input_outbox_service::next_unsettled(&db.conn, conversation_id).await {
        Ok(item) => Ok(item.map(PendingWork::Item)),
        Err(error) => {
            tracing::error!(connection_id = conn_id, error = %error, "[agent-input] outbox read failed");
            Err(())
        }
    }
}

async fn worker_snapshot(state: &Arc<tokio::sync::RwLock<SessionState>>) -> Option<WorkerSnapshot> {
    let snapshot = state.read().await;
    if matches!(
        snapshot.status,
        ConnectionStatus::Disconnected | ConnectionStatus::Error
    ) {
        return None;
    }
    let wake = Arc::clone(&snapshot.agent_input_notify).notified_owned();
    let has_tools = !snapshot.active_tool_calls.is_empty();
    let has_running_tools = snapshot.active_tool_calls.values().any(|tool| {
        matches!(
            tool.status,
            ToolCallStatus::Pending | ToolCallStatus::InProgress
        )
    });
    Some(WorkerSnapshot {
        conversation_id: snapshot.conversation_id?,
        folder_id: snapshot.folder_id?,
        turn_in_flight: snapshot.turn_in_flight,
        turn_completion_pending: snapshot.turn_completion_pending,
        // 已接管的自动回合可复用当前代际的 steering；其余后台回合继续等待。
        native_background_blocks_input: snapshot.native_background_turn.as_ref().is_some_and(
            |turn| !turn.automatic || turn.adopted_generation != Some(snapshot.turn_generation),
        ),
        turn_generation: snapshot.turn_generation,
        launch_finalized: snapshot.launch_finalized,
        launch_ready: snapshot.launch_ready.clone().notified_owned(),
        capabilities: AgentInputCapabilities::for_connection(
            snapshot.agent_type,
            snapshot.feedback_tool_available,
            snapshot.native_steering_available,
        )
        .with_current_mode(snapshot.current_mode.clone()),
        has_tools,
        has_running_tools,
        wake: Box::pin(wake),
        native_input_boundary: matches!(
            snapshot.agent_type,
            crate::models::AgentType::Codex | crate::models::AgentType::ClaudeCode
        ),
    })
}

impl WorkerTracking {
    async fn process(
        &mut self,
        context: &WorkerContext<'_>,
        item: AgentInputItem,
        mut snapshot: WorkerSnapshot,
    ) {
        self.reset(&item.id, snapshot.turn_generation);
        if snapshot.native_background_blocks_input {
            snapshot.wake.await;
            return;
        }
        if item.status == AgentInputStatus::Dispatching {
            if snapshot.turn_in_flight {
                snapshot.wake.await;
            } else {
                context.recover_stale_dispatch(&item).await;
            }
            return;
        }
        if item.payload.delivery != super::InputDelivery::Smart {
            use super::input_boundary::BoundaryResult;
            // 普通排队只在宿主空闲后核对一次原生边界，避免旧回合留下悬挂请求。
            if snapshot.turn_in_flight {
                snapshot.wake.await;
                return;
            }
            match self.boundary.wait(context, &mut snapshot, false).await {
                BoundaryResult::Changed => return,
                BoundaryResult::Failed(error) => {
                    context.fail_waiting_input(&item, error).await;
                    return;
                }
                BoundaryResult::Ready | BoundaryResult::Unsupported => {}
            }
        }
        if snapshot.turn_in_flight {
            // A native ACP wrapper may explicitly report `promptRequired`:
            // the steering request did not consume the message, and the
            // wrapper asks the host to send it as a later prompt. Keep this
            // fallback passive while the current turn is still observable;
            // treating the retained NativeSteer claim as a deferred interrupt
            // would cancel the turn a second time before normal delivery.
            if item.status == AgentInputStatus::FallbackQueued
                && item.strategy == Some(crate::acp::AgentInputStrategy::NativeSteer)
                && (item.last_error.as_deref() == Some(NATIVE_PROMPT_REQUIRED_REASON)
                    || !snapshot.capabilities.supports_feedback(&item.payload))
            {
                snapshot.wake.await;
                return;
            }
            self.process_in_flight(context, &item, snapshot).await;
            return;
        }
        self.clear();
        dispatch_next(context, item, snapshot).await;
    }

    async fn process_force_batch(
        &mut self,
        context: &WorkerContext<'_>,
        items: Vec<AgentInputItem>,
        mut snapshot: WorkerSnapshot,
    ) {
        let Some(batch_id) = items.first().and_then(|item| item.force_batch_id.clone()) else {
            return;
        };
        self.reset(&batch_id, snapshot.turn_generation);
        let had_tools = snapshot.has_tools || self.tool_for.as_deref() == Some(batch_id.as_str());
        if snapshot.native_background_blocks_input {
            snapshot.wake.await;
            return;
        }
        let first = &items[0];
        let explicit = first.strategy == Some(super::AgentInputStrategy::SafeForceNext);
        let same_turn = first.connection_id.as_deref() == Some(context.conn_id)
            && first.target_turn_generation == Some(snapshot.turn_generation);
        if explicit && first.status != AgentInputStatus::Dispatching {
            use super::input_boundary::BoundaryResult;
            let interrupt = same_turn && snapshot.turn_in_flight;
            match self.boundary.wait(context, &mut snapshot, interrupt).await {
                BoundaryResult::Changed => return,
                BoundaryResult::Failed(error) => {
                    super::agent_input_worker_force::fail_force_batch(
                        context,
                        &batch_id,
                        error.to_string(),
                    )
                    .await;
                    return;
                }
                BoundaryResult::Ready if snapshot.turn_in_flight => {
                    snapshot.wake.await;
                    return;
                }
                BoundaryResult::Unsupported | BoundaryResult::Ready => {}
            }
        }
        if snapshot.turn_in_flight {
            if explicit && (!same_turn || first.status == AgentInputStatus::Dispatching) {
                snapshot.wake.await;
                return;
            }
            if !explicit && snapshot.has_running_tools {
                self.tool_for = Some(batch_id);
            } else if self.cancel_requested_for.as_deref() != Some(batch_id.as_str())
                && (explicit || !had_tools || snapshot.capabilities.supports_post_tool_cancel())
            {
                match context
                    .manager
                    .request_safe_cancel(context.conn_id, snapshot.turn_generation)
                    .await
                {
                    Ok(()) => self.cancel_requested_for = Some(batch_id),
                    Err(error) => tracing::warn!(
                        connection_id = context.conn_id,
                        error = %error,
                        "[agent-input] force batch safe cancellation request failed"
                    ),
                }
            }
            snapshot.wake.await;
            return;
        }
        self.clear();
        dispatch_force_batch(context, items, snapshot).await;
    }
    fn reset(&mut self, id: &str, turn_generation: i64) {
        if self.turn_generation != turn_generation
            || self.tool_for.as_deref().is_some_and(|value| value != id)
        {
            self.clear();
            self.turn_generation = turn_generation;
        }
    }

    fn clear(&mut self) {
        self.boundary.reset_receipt();
        self.tool_for = None;
        self.cancel_requested_for = None;
    }

    async fn process_in_flight(
        &mut self,
        context: &WorkerContext<'_>,
        item: &AgentInputItem,
        snapshot: WorkerSnapshot,
    ) {
        let native_already_attempted =
            item.strategy == Some(crate::acp::AgentInputStrategy::NativeSteer);
        if !native_already_attempted {
            if let Some(kind) = snapshot.capabilities.native_steer_for(&item.payload) {
                dispatch_native(context, item, &snapshot, kind).await;
                return;
            }
        }
        if (native_already_attempted
            || snapshot
                .capabilities
                .native_steer_for(&item.payload)
                .is_none())
            && snapshot.capabilities.supports_feedback(&item.payload)
            && feedback_text(&item.payload).is_some()
        {
            dispatch_feedback(context, item, &snapshot).await;
            return;
        }
        if snapshot.capabilities.uses_deferred_interrupt() {
            self.observe_safe_point(context, item, &snapshot).await;
        }
        snapshot.wake.await;
    }

    async fn observe_safe_point(
        &mut self,
        context: &WorkerContext<'_>,
        item: &AgentInputItem,
        snapshot: &WorkerSnapshot,
    ) {
        if snapshot.has_running_tools {
            self.tool_for = Some(item.id.clone());
            return;
        }
        let reached = snapshot.has_tools
            && self.tool_for.as_deref() == Some(item.id.as_str())
            && self.cancel_requested_for.as_deref() != Some(item.id.as_str());
        if reached
            && snapshot.capabilities.supports_post_tool_cancel()
            && context
                .manager
                .request_safe_cancel(context.conn_id, snapshot.turn_generation)
                .await
                .is_ok()
        {
            self.cancel_requested_for = Some(item.id.clone());
        }
    }
}
