use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::features::{FeatureSnapshot, MemoryPermissions};
use crate::acp::memory_turn::MemoryTurnTracker;
use crate::models::AgentType;

const MEMORY_POLICY_UNLOADED: u64 = 0;

#[derive(Debug)]
pub struct SessionIdentity {
    connection_id: String,
    conversation_id: Option<i32>,
    cwd: PathBuf,
    agent_type: AgentType,
    gateway_server_name: String,
}

impl SessionIdentity {
    pub fn new(
        connection_id: String,
        conversation_id: Option<i32>,
        cwd: PathBuf,
        agent_type: AgentType,
        gateway_server_name: String,
    ) -> Self {
        Self {
            connection_id,
            conversation_id,
            cwd,
            agent_type,
            gateway_server_name,
        }
    }
}

/// Host-minted authority; intentionally not deserializable from MCP input.
#[derive(Debug)]
pub struct SessionAuthority {
    identity: SessionIdentity,
    features: FeatureSnapshot,
    memory: MemoryPermissions,
    cancellation: CancellationToken,
    memory_turn_tracker: Arc<MemoryTurnTracker>,
    memory_policy_loaded_nonce: Arc<AtomicU64>,
    tools_ready: super::readiness::ToolReadiness,
}

impl SessionAuthority {
    pub fn new(
        identity: SessionIdentity,
        features: FeatureSnapshot,
        memory: MemoryPermissions,
        memory_turn_tracker: Arc<MemoryTurnTracker>,
    ) -> Self {
        Self {
            identity,
            features,
            memory,
            cancellation: CancellationToken::new(),
            memory_turn_tracker,
            memory_policy_loaded_nonce: Arc::new(AtomicU64::new(MEMORY_POLICY_UNLOADED)),
            tools_ready: super::readiness::ToolReadiness::default(),
        }
    }

    pub fn with_parent_cancellation(mut self, parent: &CancellationToken) -> Self {
        self.cancellation = parent.child_token();
        self
    }

    pub fn connection_id(&self) -> &str {
        &self.identity.connection_id
    }

    pub fn conversation_id(&self) -> Option<i32> {
        self.identity.conversation_id
    }

    pub(crate) fn tools_ready(&self) -> super::readiness::ToolReadiness {
        self.tools_ready.clone()
    }

    pub fn cwd(&self) -> &Path {
        &self.identity.cwd
    }

    pub fn agent_type(&self) -> AgentType {
        self.identity.agent_type
    }

    pub fn gateway_server_name(&self) -> &str {
        &self.identity.gateway_server_name
    }

    pub fn features(&self) -> &FeatureSnapshot {
        &self.features
    }

    pub fn memory_permissions(&self) -> MemoryPermissions {
        self.memory
    }

    pub fn cancellation(&self) -> &CancellationToken {
        &self.cancellation
    }

    pub(super) fn memory_policy_state(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.memory_policy_loaded_nonce)
    }

    pub(super) fn memory_turn_tracker(&self) -> Arc<MemoryTurnTracker> {
        Arc::clone(&self.memory_turn_tracker)
    }

    fn cancel(&self) {
        self.cancellation.cancel();
    }
}

#[derive(Debug, Clone)]
pub(super) struct SessionContext {
    authority: Arc<SessionAuthority>,
    tools_generation: u64,
}

impl SessionContext {
    pub(super) fn new(authority: SessionAuthority) -> Self {
        Self {
            authority: Arc::new(authority),
            tools_generation: 0,
        }
    }

    pub(super) fn cancel(&self) {
        self.authority.cancel();
    }

    // 在 HTTP 鉴权时捕获代际，迟到的旧 tools/list 响应不能使新连接就绪。
    pub(super) fn capture_tools_generation(&mut self) {
        self.tools_generation = self.authority.tools_ready.generation();
    }

    pub(super) fn tools_generation(&self) -> u64 {
        self.tools_generation
    }
}

impl Deref for SessionContext {
    type Target = SessionAuthority;

    fn deref(&self) -> &Self::Target {
        self.authority.as_ref()
    }
}
