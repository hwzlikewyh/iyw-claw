use std::sync::Arc;

use tokio::sync::RwLock;

use super::{binding::SessionKey, error::GatewayError, routing::ModelRoute};
use crate::{
    acp::{
        agent_image_input::CodexImageScope,
        manager::ConnectionManager,
        runtime_observation::{RetryProgress, RuntimeObservation},
        types::AcpEvent,
        SessionState,
    },
    web::event_bridge::{emit_with_state_gated, EventEmitter},
};

pub(super) struct RetryTurn {
    state: Arc<RwLock<SessionState>>,
    emitter: EventEmitter,
    external_id: String,
    generation: i64,
    route: Option<ModelRoute>,
}

impl RetryTurn {
    pub(super) async fn bind(
        manager: &ConnectionManager,
        key: Option<&SessionKey>,
        path: &str,
    ) -> Result<Option<Self>, GatewayError> {
        let Some(key) = key else { return Ok(None) };
        let Some(id) = key.connection_id(manager).await else {
            return Ok(None);
        };
        let (state, emitter) = manager
            .get_state_and_emitter(&id)
            .await
            .ok_or_else(|| GatewayError::input("Local model connection expired"))?;
        let (generation, external_id, route) = {
            let current = state.read().await;
            if current.agent_type != key.agent {
                return Err(GatewayError::input("Local model connection mismatch"));
            }
            let Some(external_id) = current.external_id.as_ref() else {
                return Ok(None);
            };
            if !current.turn_in_flight {
                return Ok(None);
            }
            if key.external.as_ref().is_some_and(|id| id != external_id) {
                return Err(GatewayError::input("Local model session changed"));
            }
            let generation = current.turn_generation;
            let route = current
                .gateway_models
                .for_turn(generation)
                .filter(|_| super::routing::routes_endpoint(key.agent, path))
                .cloned();
            (generation, external_id.clone(), route)
        };
        Ok(Some(Self {
            state,
            emitter,
            generation,
            route,
            external_id,
        }))
    }

    pub(super) fn route(&self) -> Option<&ModelRoute> {
        self.route.as_ref()
    }

    /// 请求发出去之后仍可用的回合句柄：重试与回退会把 `RetryTurn` 一起交给
    /// `CloudRequest`，响应回来时需要它上报本轮实际使用的模型。
    pub(super) fn notifier(&self) -> TurnNotifier {
        TurnNotifier {
            state: Arc::clone(&self.state),
            emitter: self.emitter.clone(),
            external_id: self.external_id.clone(),
            generation: self.generation,
        }
    }

    pub(super) async fn check_route(&self) -> Result<(), GatewayError> {
        if self.route.is_some() && !self.active().await {
            return Err(GatewayError::input("The selected model's turn has ended"));
        }
        Ok(())
    }

    fn matches(&self, state: &SessionState) -> bool {
        state.turn_in_flight
            && state.turn_generation == self.generation
            && state.external_id.as_deref() == Some(&self.external_id)
    }

    pub(super) async fn active(&self) -> bool {
        self.matches(&*self.state.read().await)
    }

    pub(super) async fn image_scope(&self) -> Option<(CodexImageScope, String)> {
        let state = self.state.read().await;
        if !self.matches(&state) || state.agent_type != crate::models::AgentType::Codex {
            return None;
        }
        let scope = CodexImageScope {
            connection_id: state.connection_id.clone(),
            conversation_id: state.conversation_id,
            working_dir: state.working_dir.clone(),
        };
        Some((scope, self.external_id.clone()))
    }

    pub(super) async fn working_dir(&self) -> Option<std::path::PathBuf> {
        let state = self.state.read().await;
        self.matches(&state)
            .then(|| state.working_dir.clone())
            .flatten()
    }

    pub(super) async fn notify(&self, progress: RetryProgress) -> bool {
        let event = AcpEvent::RuntimeObservation {
            observation: RuntimeObservation::Retry(progress),
        };
        emit_with_state_gated(&self.state, &self.emitter, event, |state| {
            self.matches(state)
        })
        .await
    }
}

/// 已绑定回合的轻量句柄，只保留上报事件所需的四项。
#[derive(Clone)]
pub(super) struct TurnNotifier {
    state: Arc<RwLock<SessionState>>,
    emitter: EventEmitter,
    external_id: String,
    generation: i64,
}

impl TurnNotifier {
    fn matches(&self, state: &SessionState) -> bool {
        state.turn_in_flight
            && state.turn_generation == self.generation
            && state.external_id.as_deref() == Some(&self.external_id)
    }

    /// 上报本轮请求实际使用的模型；回合已经结束或换人时丢弃。
    pub(super) async fn notify_model(&self, model: String) -> bool {
        emit_with_state_gated(
            &self.state,
            &self.emitter,
            AcpEvent::TurnModel { model },
            |state| self.matches(state),
        )
        .await
    }
}
