use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use sea_orm::DatabaseConnection;
use tokio::sync::Mutex;

use crate::acp::agent_input_capabilities::AgentInputCapabilities;
use crate::acp::error::AcpError;
use crate::acp::manager::ConnectionManager;
use crate::acp::session_state::SessionState;
use crate::acp::{AcpEvent, AgentInputItem, AgentInputPayload, AgentInputStrategy};
use crate::db::service::agent_input_outbox_service;
use crate::db::AppDatabase;
use crate::web::event_bridge::{emit_with_state, EventEmitter};

#[derive(Default)]
pub(crate) struct AgentInputRuntime {
    db: OnceLock<Arc<AppDatabase>>,
    workers: Mutex<HashMap<String, bool>>,
    dispatch_locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl AgentInputRuntime {
    pub fn install_db(&self, db: Arc<AppDatabase>) {
        let _ = self.db.set(db);
    }

    pub fn db(&self) -> Option<Arc<AppDatabase>> {
        self.db.get().cloned()
    }

    pub(crate) async fn dispatch_lock(&self, conn_id: &str) -> Arc<Mutex<()>> {
        let mut locks = self.dispatch_locks.lock().await;
        Arc::clone(
            locks
                .entry(conn_id.to_owned())
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
    }

    pub async fn submit(
        self: &Arc<Self>,
        manager: &ConnectionManager,
        conn_id: &str,
        conversation_id: i32,
        id: String,
        payload: AgentInputPayload,
    ) -> Result<AgentInputItem, AcpError> {
        let db = self
            .db()
            .ok_or_else(|| AcpError::protocol("agent input database unavailable"))?;
        let (state, emitter) = manager
            .get_state_and_emitter(conn_id)
            .await
            .ok_or_else(|| AcpError::ConnectionNotFound(conn_id.into()))?;
        let agent_type = validate_target(&state, conversation_id).await?;
        let lock = self.dispatch_lock(conn_id).await;
        let _guard = lock.lock().await;
        let interrupt = interrupt_target(&state, conn_id, &payload).await;
        let item = agent_input_outbox_service::create(
            &db.conn,
            id,
            conversation_id,
            agent_type,
            payload,
            interrupt,
        )
        .await
        .map_err(|error| AcpError::protocol(error.to_string()))?;
        emit_input(&state, &emitter, item.clone()).await;
        self.ensure_worker(manager.clone_ref(), conn_id.to_string())
            .await;
        Ok(item)
    }

    pub(crate) async fn ensure_worker(
        self: &Arc<Self>,
        manager: ConnectionManager,
        conn_id: String,
    ) {
        let mut workers = self.workers.lock().await;
        if let Some(recheck) = workers.get_mut(&conn_id) {
            *recheck = true;
            return;
        }
        workers.insert(conn_id.clone(), false);
        let runtime = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                crate::acp::agent_input_worker::run(&runtime, &manager, &conn_id).await;
                let mut workers = runtime.workers.lock().await;
                if workers.get_mut(&conn_id).is_some_and(std::mem::take) {
                    continue;
                }
                workers.remove(&conn_id);
                return;
            }
        });
    }
}

async fn interrupt_target<'a>(
    state: &tokio::sync::RwLock<SessionState>,
    connection_id: &'a str,
    payload: &AgentInputPayload,
) -> Option<(&'a str, i64)> {
    if payload.delivery != super::InputDelivery::Interrupt {
        return None;
    }
    let session = state.read().await;
    (session.turn_in_flight && !session.turn_completion_pending)
        .then_some((connection_id, session.turn_generation))
}

pub(super) async fn validate_target(
    state: &Arc<tokio::sync::RwLock<SessionState>>,
    conversation_id: i32,
) -> Result<crate::models::AgentType, AcpError> {
    let snapshot = state.read().await;
    if snapshot.conversation_id != Some(conversation_id) {
        return Err(AcpError::protocol(
            "agent input conversation does not match connection",
        ));
    }
    Ok(snapshot.agent_type)
}

pub(crate) async fn emit_current(
    db: &AppDatabase,
    state: &Arc<tokio::sync::RwLock<SessionState>>,
    emitter: &EventEmitter,
    id: &str,
) {
    match agent_input_outbox_service::get(&db.conn, id).await {
        Ok(Some(item)) => emit_input(state, emitter, item).await,
        Ok(None) => {}
        Err(error) => {
            tracing::error!(input_id = id, error = %error, "[agent-input] failed to reload state");
        }
    }
}

pub(super) async fn emit_input(
    state: &Arc<tokio::sync::RwLock<SessionState>>,
    emitter: &EventEmitter,
    item: AgentInputItem,
) {
    let capabilities = {
        let snapshot = state.read().await;
        AgentInputCapabilities::for_connection(
            snapshot.agent_type,
            snapshot.feedback_tool_available,
            snapshot.native_steering_available,
        )
        .with_current_mode(snapshot.current_mode.clone())
    };
    tracing::info!(
        input_id = %item.id,
        conversation_id = item.conversation_id,
        agent_type = %item.agent_type,
        status = item.status.as_str(),
        strategy = item.strategy.map(AgentInputStrategy::as_str),
        delivery = ?item.payload.delivery,
        payload_blocks = item.payload.blocks.len(),
        native_steer_eligible = capabilities.native_steer_for(&item.payload).is_some(),
        feedback_eligible = capabilities.supports_feedback(&item.payload),
        "[agent-input] state changed"
    );
    emit_with_state(
        state,
        emitter,
        AcpEvent::AgentInputChanged {
            item: item.client_projection(),
        },
    )
    .await;
}

impl ConnectionManager {
    pub async fn submit_agent_input(
        &self,
        db: &AppDatabase,
        conn_id: &str,
        conversation_id: i32,
        id: String,
        payload: AgentInputPayload,
    ) -> Result<AgentInputItem, AcpError> {
        let _operation_guard = self.acquire_operation_read().await?;
        self.agent_input_runtime.install_db(Arc::new(AppDatabase {
            conn: db.conn.clone(),
        }));
        self.agent_input_runtime
            .submit(self, conn_id, conversation_id, id, payload)
            .await
    }

    pub async fn queue_agent_input(
        &self,
        db: &AppDatabase,
        conversation_id: i32,
        agent_type: crate::models::AgentType,
        id: String,
        payload: AgentInputPayload,
    ) -> Result<AgentInputItem, AcpError> {
        let _operation_guard = self.acquire_operation_read().await?;
        self.agent_input_runtime.install_db(Arc::new(AppDatabase {
            conn: db.conn.clone(),
        }));
        let connection = self
            .find_connection_by_conversation_id(conversation_id)
            .await;
        let target = match connection.as_deref() {
            Some(id) => self.get_state_and_emitter(id).await,
            None => None,
        };
        let interrupt = match (&target, connection.as_deref()) {
            (Some((state, _)), Some(id)) => interrupt_target(state, id, &payload).await,
            _ => None,
        };
        let item = agent_input_outbox_service::create(
            &db.conn,
            id,
            conversation_id,
            agent_type,
            payload,
            interrupt,
        )
        .await
        .map_err(|error| AcpError::protocol(error.to_string()))?;
        let Some(conn_id) = self
            .find_connection_by_conversation_id(conversation_id)
            .await
        else {
            return Ok(item);
        };
        if let Some((state, emitter)) = self.get_state_and_emitter(&conn_id).await {
            let lock = self.agent_input_runtime.dispatch_lock(&conn_id).await;
            let _guard = lock.lock().await;
            emit_current(db, &state, &emitter, &item.id).await;
            self.agent_input_runtime
                .ensure_worker(self.clone_ref(), conn_id)
                .await;
        }
        Ok(item)
    }

    pub async fn request_safe_cancel(
        &self,
        conn_id: &str,
        expected_turn_generation: i64,
    ) -> Result<(), AcpError> {
        let cmd_tx = {
            let connections = self.connections.lock().await;
            connections
                .get(conn_id)
                .ok_or_else(|| AcpError::ConnectionNotFound(conn_id.into()))?
                .cmd_tx
                .clone()
        };
        cmd_tx
            .send(crate::acp::connection::ConnectionCommand::SafeCancel {
                expected_turn_generation,
            })
            .await
            .map_err(|_| AcpError::ProcessExited)
    }

    pub(crate) async fn request_native_steer(
        &self,
        conn_id: &str,
        message_id: String,
        blocks: Vec<crate::acp::types::PromptInputBlock>,
        expected_turn_generation: i64,
    ) -> Result<
        (
            crate::acp::agent_input_capabilities::NativeSteerOutcome,
            tokio::sync::oneshot::Sender<()>,
        ),
        AcpError,
    > {
        let _operation_guard = self.acquire_operation_read().await?;
        let (cmd_tx, state, agent_type) = {
            let connections = self.connections.lock().await;
            let connection = connections
                .get(conn_id)
                .ok_or_else(|| AcpError::ConnectionNotFound(conn_id.into()))?;
            (
                connection.cmd_tx.clone(),
                connection.state.clone(),
                connection.agent_type,
            )
        };
        let blocks = self
            .prepare_agent_image_inputs(agent_type, &state, None, blocks)
            .await?;
        let blocks = if let Some(db) = self.agent_input_runtime.db() {
            let id = state.read().await.conversation_id;
            crate::commands::knowledge::message_sources::prepare_native(&db.conn, id, blocks)
                .await
                .map_err(|error| AcpError::protocol(error.to_string()))?
        } else {
            blocks
        };
        let user_context = self.image_tool_context(&state, None, &blocks).await;
        let codex_image_validation = if agent_type == crate::models::AgentType::Codex
            && blocks
                .iter()
                .any(|block| matches!(block, crate::acp::types::PromptInputBlock::Image { .. }))
        {
            Some((
                self.agent_image_data_dir()?.to_path_buf(),
                Self::image_scope(&state, None).await,
            ))
        } else {
            None
        };
        let (reply, response) = tokio::sync::oneshot::channel();
        let (settled, settlement) = tokio::sync::oneshot::channel();
        cmd_tx
            .send(crate::acp::connection::ConnectionCommand::NativeSteer {
                message_id,
                blocks,
                user_context,
                codex_image_validation,
                expected_turn_generation,
                reply,
                settled: settlement,
            })
            .await
            .map_err(|_| AcpError::ProcessExited)?;
        Ok((
            response.await.map_err(|_| AcpError::ProcessExited)?,
            settled,
        ))
    }

    pub async fn delete_agent_input(
        &self,
        db: &AppDatabase,
        conn_id: &str,
        conversation_id: i32,
        id: &str,
    ) -> Result<AgentInputItem, AcpError> {
        let (state, emitter) = self
            .get_state_and_emitter(conn_id)
            .await
            .ok_or_else(|| AcpError::ConnectionNotFound(conn_id.into()))?;
        validate_target(&state, conversation_id).await?;
        let existing = agent_input_outbox_service::get(&db.conn, id)
            .await
            .map_err(|error| AcpError::protocol(error.to_string()))?
            .ok_or_else(|| AcpError::protocol("agent input not found"))?;
        if existing.conversation_id != conversation_id {
            return Err(AcpError::protocol(
                "agent input conversation does not match connection",
            ));
        }
        let changed = agent_input_outbox_service::delete_waiting(&db.conn, id)
            .await
            .map_err(|error| AcpError::protocol(error.to_string()))?;
        if !changed {
            return Err(AcpError::protocol("agent input can no longer be deleted"));
        }
        let item = agent_input_outbox_service::get(&db.conn, id)
            .await
            .map_err(|error| AcpError::protocol(error.to_string()))?
            .ok_or_else(|| AcpError::protocol("agent input not found"))?;
        emit_input(&state, &emitter, item.clone()).await;
        Ok(item)
    }

    pub async fn retry_agent_input(
        &self,
        db: &AppDatabase,
        conn_id: &str,
        conversation_id: i32,
        id: &str,
    ) -> Result<AgentInputItem, AcpError> {
        let (state, emitter) = self
            .get_state_and_emitter(conn_id)
            .await
            .ok_or_else(|| AcpError::ConnectionNotFound(conn_id.into()))?;
        validate_target(&state, conversation_id).await?;
        let existing = agent_input_outbox_service::get(&db.conn, id)
            .await
            .map_err(|error| AcpError::protocol(error.to_string()))?
            .ok_or_else(|| AcpError::protocol("agent input not found"))?;
        if existing.conversation_id != conversation_id {
            return Err(AcpError::protocol(
                "agent input conversation does not match connection",
            ));
        }
        let changed = agent_input_outbox_service::retry_failed(&db.conn, id)
            .await
            .map_err(|error| AcpError::protocol(error.to_string()))?;
        if !changed {
            return Err(AcpError::protocol("agent input is not retryable"));
        }
        let item = agent_input_outbox_service::get(&db.conn, id)
            .await
            .map_err(|error| AcpError::protocol(error.to_string()))?
            .ok_or_else(|| AcpError::protocol("agent input not found"))?;
        emit_input(&state, &emitter, item.clone()).await;
        self.agent_input_runtime
            .ensure_worker(self.clone_ref(), conn_id.to_owned())
            .await;
        Ok(item)
    }

    pub(crate) async fn resume_agent_inputs(&self, db: &DatabaseConnection, conn_id: &str) {
        self.agent_input_runtime
            .install_db(Arc::new(AppDatabase { conn: db.clone() }));
        self.agent_input_runtime
            .ensure_worker(self.clone_ref(), conn_id.to_owned())
            .await;
    }

    pub async fn finish_agent_input_turn_settlement(&self, conn_id: &str, generation: i64) {
        crate::acp::agent_input_native_turn::finish_settlement(self, conn_id, generation).await;
    }
}
