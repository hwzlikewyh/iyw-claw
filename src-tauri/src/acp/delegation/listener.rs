//! Main-process side of the `iyw-claw-mcp` round-trip: accept UDS / named-pipe
//! connections from companion processes, validate the per-launch token,
//! resolve the parent's current conversation, and hand off to the broker.
//!
//! The listener is intentionally tiny — most of the work (depth checking,
//! spawn lifecycle, timeout, cancellation) happens inside
//! [`DelegationBroker`]. The listener is the boundary between the wire and
//! the broker, plus the place where the per-launch token policy is enforced.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use async_trait::async_trait;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{watch, RwLock};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::acp::audio_transcription::AudioTranscriptionAccess;
use crate::acp::automation_tools::{
    AutomationAgentService, ScheduledTaskOperation, ScheduledTaskRequest,
    REQUIRED_SCHEDULED_TASK_TOOLS,
};
use crate::acp::delegation::broker::{DelegationBroker, StatusWait};
use crate::acp::delegation::mutation_gate::{MutationGate, MutationLease};
use crate::acp::delegation::transport::{
    read_frame, write_frame, BrokerArtifactsRequest, BrokerAskRequest,
    BrokerAudioTranscriptionQueryRequest, BrokerAudioTranscriptionRequest, BrokerBrowserRequest,
    BrokerCancelRequest, BrokerCancelTaskRequest, BrokerCommitFeedbackRequest,
    BrokerCompanionReadyRequest, BrokerFeedbackRequest, BrokerImageAnalysisRequest,
    BrokerMemoryAdminRequest, BrokerMemoryAppendRequest, BrokerMemoryDocumentsReadRequest,
    BrokerMemoryPolicyRequest, BrokerMemoryProposalRequest, BrokerMemoryProposalResult,
    BrokerMemoryRecallRequest, BrokerMessage, BrokerRequest, BrokerResponse,
    BrokerSessionHistorySearchRequest, BrokerSessionRequest, BrokerStatusRequest,
    BrokerUserProfileRequest, COMPANION_PROTOCOL_VERSION,
};
use crate::acp::delegation::types::{DelegationRequest, DelegationTaskReport, TaskStatus};
use crate::acp::feedback::{PendingFeedback, SessionFeedbackAccess};
use crate::acp::image_analysis::{ImageAnalysisAccess, ANALYZE_IMAGE_TOOL};
use crate::acp::question::{QuestionOutcome, RegisteredQuestion, SessionQuestionAccess};
use crate::acp::session_info::{SessionInfo, SessionInfoAccess};
use crate::models::AgentType;
use crate::user_memory::{
    AgentMemoryAppend, AgentMemoryProposal, CandidateObservationSource, UserMemoryAppendResult,
    UserMemoryProposalResult, UserMemoryRecallRequest, UserMemoryService, APPEND_USER_MEMORY_TOOL,
    MEMORY_RECALL_TOOL, PROPOSE_USER_MEMORY_TOOL,
};
use serde_json::Value;

mod memory_review;

const MEMORY_ADMIN_TOOLS: [&str; 12] = [
    "get_user_memory_maintenance",
    "resolve_user_memory_review",
    "list_user_memory_candidates",
    "resolve_user_memory_candidate",
    "delete_user_memory_candidate",
    "get_user_memory_harvest_status",
    "rescan_user_memory_harvest",
    "rebuild_user_memory_candidate_index",
    "get_user_memory_settings",
    "update_user_memory_documents",
    "correct_user_memory",
    "retire_user_memory",
];

/// Hard ceiling on a *positive* `get_delegation_status` long-poll, so a single
/// MCP tool call can't block the companion's round-trip unbounded. The child
/// keeps running past this; the LLM simply re-issues the wait. An explicit
/// `wait_ms = 0` opts out of the ceiling and blocks until the task is terminal.
const STATUS_WAIT_MAX_MS: u64 = 60_000;
const ASK_USER_QUESTION_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(600);
const MAX_COMPANION_VERSION_CHARS: usize = 128;
const MAX_COMPANION_TOOL_NAME_CHARS: usize = 128;
const MAX_COMPANION_TOOLS: usize = 128;

/// Pluggable "what conversation is this parent currently in?" lookup. The
/// production impl wraps `ConnectionManager.get_state`; tests use an
/// in-memory map.
///
/// Kept as a trait so the listener can be unit-tested without spinning up a
/// real `ConnectionManager` or RwLock<SessionState>.
#[async_trait]
pub trait ParentSessionLookup: Send + Sync {
    async fn current_conversation_id(&self, parent_connection_id: &str) -> Option<i32>;

    async fn current_turn_generation(&self, _parent_connection_id: &str) -> Option<i64> {
        None
    }

    async fn current_assistant_message_id(&self, _parent_connection_id: &str) -> Option<String> {
        None
    }
}

#[async_trait]
pub trait TaskArtifactAccess: Send + Sync {
    async fn manage_task_artifacts(
        &self,
        _context: super::artifact_tool::ArtifactContext,
        _operation: super::artifact_tool::ArtifactOperation,
    ) -> Value {
        serde_json::json!({"error": "artifact_management_unavailable"})
    }

    async fn register_task_artifacts(
        &self,
        connection_id: &str,
        conversation_id: i32,
        message_id: Option<String>,
        turn_generation: Option<i64>,
        working_dir: &Path,
        files: Vec<String>,
        display_names: Vec<Option<String>>,
    ) -> Value;
}

#[async_trait]
pub trait UserProfileAccess: Send + Sync {
    async fn current_profile(&self) -> Value;
}

/// Per-launch token entry. Bound at MCP injection time and revoked on parent
/// connection teardown.
#[derive(Debug, Clone)]
pub struct TokenEntry {
    pub memory_login_epoch: u64,
    pub parent_connection_id: String,
    pub bot_member: bool,
    pub working_dir: PathBuf,
    /// Normalized host-derived workspace identity for read scope. The model
    /// cannot provide or override this value in a recall request.
    pub memory_workspace_key: String,
    /// Agent identity captured when the companion token was minted. Memory
    /// append requests never accept an Agent type from the LLM.
    pub agent_type: AgentType,
    /// Launch-snapshot authorization. Existing sessions retain this value until
    /// reconnect even if the user changes the policy in Settings.
    pub memory_write_enabled: bool,
    /// Independent launch-snapshot authorization for conservative proposals.
    pub memory_proposal_enabled: bool,
    /// Independent launch-snapshot authorization for read-only recall.
    pub memory_recall_enabled: bool,
    /// Independent launch-snapshot authorization for current document reads.
    pub memory_documents_read_enabled: bool,
    pub memory_management_enabled: bool,
    /// Stable hash-derived provenance id; raw launch tokens are never persisted.
    pub opaque_source_id: String,
    /// Read-only authority for the current accepted turn nonce.
    pub memory_turn_tracker: Arc<crate::acp::memory_turn::MemoryTurnTracker>,
    /// Shared host policy handshake state used by both gateway and direct
    /// companion memory routes.
    pub memory_policy_loaded_nonce: Arc<std::sync::atomic::AtomicU64>,
    /// Cancels in-flight channel mutations when the launch token is revoked.
    pub cancellation: tokio_util::sync::CancellationToken,
    /// Serializes irreversible work against token revocation.
    pub mutation_gate: Arc<MutationGate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionReadyReport {
    pub version: String,
    pub protocol_version: u32,
    pub tools: Vec<String>,
}

struct RegisteredToken {
    entry: TokenEntry,
    ready: watch::Sender<CompanionReadyState>,
}

struct CompanionReadyCandidate {
    ready: watch::Sender<CompanionReadyState>,
    parent_connection_id: String,
    version: String,
    protocol_version: u32,
    tools: Vec<String>,
    append_required: bool,
    proposal_required: bool,
    recall_required: bool,
    documents_read_required: bool,
    management_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CompanionReadyState {
    NotRequired,
    Pending,
    Ready(CompanionReadyReport),
    Disabled,
}

#[derive(Default)]
pub struct TokenRegistry {
    inner: RwLock<HashMap<String, RegisteredToken>>,
    listener_ready: AtomicBool,
}

impl TokenRegistry {
    pub async fn register(&self, token: String, entry: TokenEntry) {
        self.register_with_state(token, entry, CompanionReadyState::NotRequired)
            .await;
    }

    pub async fn register_companion(&self, token: String, entry: TokenEntry) {
        self.register_with_state(token, entry, CompanionReadyState::Pending)
            .await;
    }

    async fn register_with_state(
        &self,
        token: String,
        entry: TokenEntry,
        state: CompanionReadyState,
    ) {
        let (ready, _) = watch::channel(state);
        self.inner
            .write()
            .await
            .insert(token, RegisteredToken { entry, ready });
    }

    pub async fn revoke(&self, token: &str) {
        let entry = self
            .inner
            .read()
            .await
            .get(token)
            .map(|registered| registered.entry.clone());
        let Some(entry) = entry else {
            return;
        };
        entry.cancellation.cancel();
        self.retire_token(token.to_string(), entry).await;
    }

    pub async fn lookup(&self, token: &str) -> Option<TokenEntry> {
        self.inner
            .read()
            .await
            .get(token)
            .filter(|registered| !registered.entry.cancellation.is_cancelled())
            .map(effective_token_entry)
    }

    /// Re-resolve the token and acquire the gate immediately before the
    /// irreversible domain call. A revoke either advances the gate generation
    /// first, or waits for the returned lease to leave the commit section.
    pub async fn acquire_mutation_commit(
        &self,
        token: &str,
        expected: &TokenEntry,
    ) -> Option<MutationLease> {
        let current = self.lookup(token).await?;
        if !Arc::ptr_eq(&current.mutation_gate, &expected.mutation_gate) {
            return None;
        }
        current.mutation_gate.acquire(&current.cancellation).await
    }

    /// Drop every token whose `parent_connection_id` matches. Used on parent
    /// connection teardown so a leaked token can't be reused.
    pub async fn revoke_by_parent(&self, parent_connection_id: &str) {
        let entries = {
            let entries = self.inner.read().await;
            entries
                .iter()
                .filter(|(_, registered)| {
                    registered.entry.parent_connection_id == parent_connection_id
                })
                .map(|(token, registered)| (token.clone(), registered.entry.clone()))
                .collect::<Vec<_>>()
        };
        // Cancel every matching token before awaiting any mutation barrier. If
        // the outer shutdown budget interrupts the loop, all remaining entries
        // are already fail-closed and can be retried on the next pass.
        for (_, entry) in &entries {
            entry.cancellation.cancel();
        }
        for (token, entry) in entries {
            self.retire_token(token, entry).await;
        }
    }

    pub async fn record_companion_ready(&self, request: BrokerCompanionReadyRequest) -> bool {
        let registered = self
            .inner
            .read()
            .await
            .get(&request.token)
            .filter(|entry| !entry.entry.cancellation.is_cancelled())
            .map(|entry| {
                (
                    entry.ready.clone(),
                    entry.entry.parent_connection_id.clone(),
                    entry.entry.memory_write_enabled,
                    entry.entry.memory_proposal_enabled,
                    entry.entry.memory_recall_enabled,
                    entry.entry.memory_documents_read_enabled,
                )
            });
        let Some((
            ready,
            parent_connection_id,
            append_required,
            proposal_required,
            recall_required,
            documents_read_required,
        )) = registered
        else {
            tracing::warn!("rejected companion readiness report with unknown token");
            return false;
        };
        CompanionReadyCandidate {
            ready,
            parent_connection_id,
            version: bounded_companion_version(&request.version),
            protocol_version: request.protocol_version,
            tools: bounded_companion_tools(request.tools),
            append_required,
            proposal_required,
            recall_required,
            documents_read_required,
            management_required: false,
        }
        .publish()
    }

    pub async fn wait_for_companion_ready(
        &self,
        token: &str,
        timeout: std::time::Duration,
    ) -> Option<CompanionReadyReport> {
        let mut receiver = self
            .inner
            .read()
            .await
            .get(token)
            .filter(|registered| !registered.entry.cancellation.is_cancelled())
            .map(|registered| registered.ready.subscribe())?;
        if let Some(outcome) = companion_ready_outcome(&receiver.borrow()) {
            return outcome;
        }
        let waited = tokio::time::timeout(timeout, async move {
            loop {
                receiver.changed().await.ok()?;
                if let Some(outcome) = companion_ready_outcome(&receiver.borrow_and_update()) {
                    return outcome;
                }
            }
        })
        .await;
        match waited {
            Ok(outcome) => outcome,
            Err(_) => self.disable_pending_companion(token).await,
        }
    }

    async fn disable_pending_companion(&self, token: &str) -> Option<CompanionReadyReport> {
        let ready = self
            .inner
            .read()
            .await
            .get(token)
            .map(|registered| registered.ready.clone())?;
        ready.send_if_modified(|current| {
            if !matches!(current, CompanionReadyState::Pending) {
                return false;
            }
            *current = CompanionReadyState::Disabled;
            true
        });
        let outcome = match &*ready.borrow() {
            CompanionReadyState::Ready(report) => Some(report.clone()),
            _ => None,
        };
        outcome
    }

    async fn retire_token(&self, token: String, entry: TokenEntry) {
        entry.cancellation.cancel();
        entry.memory_turn_tracker.deactivate_turn();
        if let Some(registered) = self.inner.read().await.get(&token) {
            disable_pending_ready(&registered.ready);
        }
        entry.mutation_gate.close().await;
        let mut entries = self.inner.write().await;
        let same_entry = entries.get(&token).is_some_and(|registered| {
            Arc::ptr_eq(&registered.entry.mutation_gate, &entry.mutation_gate)
        });
        if same_entry {
            entries.remove(&token);
        }
    }

    pub fn listener_ready(&self) -> bool {
        self.listener_ready.load(Ordering::Acquire)
    }
}

impl CompanionReadyCandidate {
    fn publish(self) -> bool {
        if !self.protocol_compatible() || !self.required_tools_present() {
            disable_pending_ready(&self.ready);
            return false;
        }
        self.log_package_skew();
        let report = CompanionReadyReport {
            version: self.version,
            protocol_version: self.protocol_version,
            tools: self.tools,
        };
        self.ready.send_if_modified(|current| {
            if !matches!(current, CompanionReadyState::Pending) {
                return false;
            }
            *current = CompanionReadyState::Ready(report);
            true
        })
    }

    fn protocol_compatible(&self) -> bool {
        if self.protocol_version != COMPANION_PROTOCOL_VERSION {
            tracing::warn!(
                connection_id = %self.parent_connection_id,
                expected_protocol = COMPANION_PROTOCOL_VERSION,
                detected_protocol = self.protocol_version,
                detected_version = %self.version,
                advertised_tools = ?self.tools,
                "rejected protocol-incompatible companion readiness report"
            );
            return false;
        }
        true
    }

    fn required_tools_present(&self) -> bool {
        let missing_image_analysis = !self.tools.iter().any(|tool| tool == ANALYZE_IMAGE_TOOL);
        let missing_automation_tools = REQUIRED_SCHEDULED_TASK_TOOLS
            .iter()
            .copied()
            .filter(|required| !self.tools.iter().any(|tool| tool == required))
            .collect::<Vec<_>>();
        let missing_channel_tools = crate::acp::channel_tools::CHANNEL_TOOL_NAMES
            .iter()
            .copied()
            .filter(|required| !self.tools.iter().any(|tool| tool == required))
            .collect::<Vec<_>>();
        let missing_append = self.append_required
            && !self
                .tools
                .iter()
                .any(|tool| tool == APPEND_USER_MEMORY_TOOL);
        let missing_proposal = self.proposal_required
            && !self
                .tools
                .iter()
                .any(|tool| tool == PROPOSE_USER_MEMORY_TOOL);
        let missing_recall =
            self.recall_required && !self.tools.iter().any(|tool| tool == MEMORY_RECALL_TOOL);
        let missing_documents_read = self.documents_read_required
            && !self
                .tools
                .iter()
                .any(|tool| tool == crate::user_memory::READ_USER_MEMORY_DOCUMENTS_TOOL);
        let missing_management = self.management_required
            && MEMORY_ADMIN_TOOLS
                .iter()
                .any(|required| !self.tools.iter().any(|tool| tool == required));
        if missing_image_analysis
            || !missing_automation_tools.is_empty()
            || missing_append
            || missing_proposal
            || missing_recall
            || missing_documents_read
            || missing_management
            || !missing_channel_tools.is_empty()
        {
            tracing::warn!(
                connection_id = %self.parent_connection_id,
                protocol_version = self.protocol_version,
                detected_version = %self.version,
                append_required = self.append_required,
                proposal_required = self.proposal_required,
                recall_required = self.recall_required,
                missing_recall,
                documents_read_required = self.documents_read_required,
                missing_documents_read,
                missing_management,
                missing_image_analysis,
                missing_automation_tools = ?missing_automation_tools,
                missing_channel_tools = ?missing_channel_tools,
                advertised_tools = ?self.tools,
                "rejected companion readiness report missing required tools"
            );
            return false;
        }
        true
    }

    fn log_package_skew(&self) {
        if self.version != env!("CARGO_PKG_VERSION") {
            tracing::info!(
                connection_id = %self.parent_connection_id,
                expected_version = env!("CARGO_PKG_VERSION"),
                detected_version = %self.version,
                protocol_version = self.protocol_version,
                "accepted package-version-skewed companion via compatible protocol"
            );
        }
    }
}

fn bounded_companion_version(version: &str) -> String {
    version.chars().take(MAX_COMPANION_VERSION_CHARS).collect()
}

fn disable_pending_ready(ready: &watch::Sender<CompanionReadyState>) {
    ready.send_if_modified(|current| {
        if !matches!(current, CompanionReadyState::Pending) {
            return false;
        }
        *current = CompanionReadyState::Disabled;
        true
    });
}

fn bounded_companion_tools(tools: Vec<String>) -> Vec<String> {
    let mut tools = tools
        .into_iter()
        .filter(|tool| !tool.trim().is_empty())
        .map(|tool| tool.chars().take(MAX_COMPANION_TOOL_NAME_CHARS).collect())
        .collect::<Vec<String>>();
    tools.sort();
    tools.dedup();
    tools.truncate(MAX_COMPANION_TOOLS);
    tools
}

fn effective_token_entry(registered: &RegisteredToken) -> TokenEntry {
    let mut entry = registered.entry.clone();
    if entry.memory_login_epoch != crate::user_memory::login_epoch() {
        entry.memory_recall_enabled = false;
        entry.memory_proposal_enabled = false;
        entry.memory_management_enabled = false;
        entry.memory_write_enabled = false;
        entry.memory_documents_read_enabled = false;
    }
    match &*registered.ready.borrow() {
        CompanionReadyState::NotRequired => {}
        CompanionReadyState::Ready(report) => {
            entry.memory_write_enabled &= report
                .tools
                .iter()
                .any(|tool| tool == APPEND_USER_MEMORY_TOOL);
            entry.memory_proposal_enabled &= report
                .tools
                .iter()
                .any(|tool| tool == PROPOSE_USER_MEMORY_TOOL);
            entry.memory_recall_enabled &=
                report.tools.iter().any(|tool| tool == MEMORY_RECALL_TOOL);
            entry.memory_documents_read_enabled &= report
                .tools
                .iter()
                .any(|tool| tool == crate::user_memory::READ_USER_MEMORY_DOCUMENTS_TOOL);
            entry.memory_management_enabled &= MEMORY_ADMIN_TOOLS
                .iter()
                .all(|tool| report.tools.iter().any(|advertised| advertised == tool));
        }
        CompanionReadyState::Pending | CompanionReadyState::Disabled => {
            entry.memory_write_enabled = false;
            entry.memory_proposal_enabled = false;
            entry.memory_recall_enabled = false;
            entry.memory_documents_read_enabled = false;
            entry.memory_management_enabled = false;
        }
    }
    entry
}

fn companion_ready_outcome(state: &CompanionReadyState) -> Option<Option<CompanionReadyReport>> {
    match state {
        CompanionReadyState::Pending => None,
        CompanionReadyState::Ready(report) => Some(Some(report.clone())),
        CompanionReadyState::NotRequired | CompanionReadyState::Disabled => Some(None),
    }
}

fn log_memory_unavailable(operation: &str, reason: &str, content_chars: usize) {
    tracing::warn!(
        target: "user_memory",
        route = "mcp_companion",
        operation,
        error_code = "memory_session_unavailable",
        reason,
        content_chars,
        "agent memory route unavailable"
    );
}

fn log_memory_document_read_unavailable(reason: &str, document_count: usize) {
    tracing::warn!(
        target: "user_memory",
        route = "mcp_companion",
        operation = "document_read",
        error_code = "memory_session_unavailable",
        reason,
        document_count,
        "agent memory document read unavailable"
    );
}

fn log_memory_append_result(
    entry: &TokenEntry,
    content_chars: usize,
    result: &Result<UserMemoryAppendResult, crate::app_error::AppCommandError>,
) {
    match result {
        Ok(value) => tracing::info!(
            target: "user_memory",
            route = "mcp_companion",
            operation = "append",
            connection_id = %entry.parent_connection_id,
            agent_type = ?entry.agent_type,
            content_chars,
            appended = value.appended,
            "agent memory append completed"
        ),
        Err(error) => tracing::warn!(
            target: "user_memory",
            route = "mcp_companion",
            operation = "append",
            connection_id = %entry.parent_connection_id,
            agent_type = ?entry.agent_type,
            content_chars,
            error_code = ?error.code,
            error = %error,
            "agent memory append failed"
        ),
    }
}

fn browser_unavailable(code: &str) -> Value {
    serde_json::json!({
        "error": {
            "code": code,
            "message": "The shared browser is unavailable for this Agent session.",
            "retryable": true,
            "effectMayHaveOccurred": false,
        }
    })
}

fn browser_operation_mutates(tool: &str, input: &Value) -> bool {
    if tool == "browser" {
        let action = input
            .get("action")
            .or_else(|| input.get("op"))
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase);
        return !matches!(
            action.as_deref(),
            Some("list_tabs" | "snapshot" | "read" | "wait")
        );
    }
    matches!(
        tool,
        "browser_open"
            | "browser_command"
            | "browser_click"
            | "browser_fill"
            | "browser_press"
            | "browser_scroll"
            | "browser_screenshot"
            | "browser_close_tab"
            | "browser_request_user_action"
            | "browser_present"
            | "browser_close_window"
    )
}

fn automation_operation_mutates(operation: ScheduledTaskOperation) -> bool {
    matches!(
        operation,
        ScheduledTaskOperation::CreateBot
            | ScheduledTaskOperation::CreateBotGroup
            | ScheduledTaskOperation::ManageBots
            | ScheduledTaskOperation::Create
            | ScheduledTaskOperation::Update
            | ScheduledTaskOperation::Delete
    )
}

fn log_memory_proposal_result(
    entry: &TokenEntry,
    content_chars: usize,
    result: &Result<UserMemoryProposalResult, crate::app_error::AppCommandError>,
) {
    match result {
        Ok(value) => tracing::info!(
            target: "user_memory",
            route = "mcp_companion",
            operation = "proposal",
            connection_id = %entry.parent_connection_id,
            agent_type = ?entry.agent_type,
            content_chars,
            observation_added = value.observation_added,
            confirmation_recommended = value.confirmation_recommended,
            "agent memory proposal completed"
        ),
        Err(error) => tracing::warn!(
            target: "user_memory",
            route = "mcp_companion",
            operation = "proposal",
            connection_id = %entry.parent_connection_id,
            agent_type = ?entry.agent_type,
            content_chars,
            error_code = ?error.code,
            error = %error,
            "agent memory proposal failed"
        ),
    }
}

struct ListenerReadinessGuard {
    tokens: Arc<TokenRegistry>,
}

impl ListenerReadinessGuard {
    fn new(tokens: Arc<TokenRegistry>) -> Self {
        tokens.listener_ready.store(true, Ordering::Release);
        Self { tokens }
    }
}

impl Drop for ListenerReadinessGuard {
    fn drop(&mut self) {
        self.tokens.listener_ready.store(false, Ordering::Release);
    }
}

pub struct DelegationListener {
    pub broker: Arc<DelegationBroker>,
    pub tokens: Arc<TokenRegistry>,
    pub parent_lookup: Arc<dyn ParentSessionLookup>,
    /// Pulls pending live-feedback notes for the `check_user_feedback` tool.
    /// Shares the same `tokens` registry and parent-connection scoping as the
    /// delegation arms — one companion, one socket, two features.
    pub feedback: Arc<dyn SessionFeedbackAccess>,
    /// Registers / cancels the blocking `ask_user_question` tool's pending
    /// questions. Same `tokens` registry and parent-connection scoping.
    pub questions: Arc<dyn SessionQuestionAccess>,
    /// Resolves a referenced session for the `get_session_info` tool. Unlike the
    /// other arms this is NOT parent-scoped — it looks any non-deleted session up
    /// by its iyw-claw conversation id (still token-gated against an invalid caller).
    pub session_info: Arc<dyn SessionInfoAccess>,
    /// Reads the current account identity through a safe display-field allowlist.
    pub user_profile: Arc<dyn UserProfileAccess>,
    /// Backend-owned memory store shared with Settings and prompt snapshots.
    pub user_memory: Arc<UserMemoryService>,
    pub artifacts: Arc<dyn TaskArtifactAccess>,
    pub image_analysis: Arc<dyn ImageAnalysisAccess>,
    pub audio_transcription: Arc<dyn AudioTranscriptionAccess>,
    /// Global scheduled-task CRUD service. Its CLI route is intentionally
    /// tokenless because every local Agent already has terminal authority.
    pub automation: Arc<AutomationAgentService>,
    pub channel_tools: Arc<crate::acp::channel_tools::ChannelToolService>,
    pub browser: Option<crate::browser::BrowserSessionManager>,
    pub confirmations:
        Arc<dyn crate::acp::channel_tools::confirmation::SessionChannelConfirmationAccess>,
}

impl DelegationListener {
    fn log_connection_failure(error: &std::io::Error) {
        let peer_closed = matches!(
            error.kind(),
            std::io::ErrorKind::BrokenPipe
                | std::io::ErrorKind::ConnectionAborted
                | std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::UnexpectedEof
        ) || (cfg!(windows) && error.raw_os_error() == Some(232));
        if peer_closed {
            tracing::debug!(
                error = %error,
                kind = ?error.kind(),
                "[delegation] peer closed connection"
            );
        } else {
            tracing::error!(
                error = %error,
                kind = ?error.kind(),
                "[delegation] connection failed"
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        broker: Arc<DelegationBroker>,
        tokens: Arc<TokenRegistry>,
        parent_lookup: Arc<dyn ParentSessionLookup>,
        feedback: Arc<dyn SessionFeedbackAccess>,
        questions: Arc<dyn SessionQuestionAccess>,
        session_info: Arc<dyn SessionInfoAccess>,
        user_profile: Arc<dyn UserProfileAccess>,
        user_memory: Arc<UserMemoryService>,
        artifacts: Arc<dyn TaskArtifactAccess>,
        image_analysis: Arc<dyn ImageAnalysisAccess>,
        audio_transcription: Arc<dyn AudioTranscriptionAccess>,
        automation: Arc<AutomationAgentService>,
        channel_tools: Arc<crate::acp::channel_tools::ChannelToolService>,
        browser: Option<crate::browser::BrowserSessionManager>,
        confirmations: Arc<
            dyn crate::acp::channel_tools::confirmation::SessionChannelConfirmationAccess,
        >,
    ) -> Arc<Self> {
        Arc::new(Self {
            broker,
            tokens,
            parent_lookup,
            feedback,
            questions,
            session_info,
            user_profile,
            user_memory,
            artifacts,
            image_analysis,
            audio_transcription,
            automation,
            channel_tools,
            browser,
            confirmations,
        })
    }

    /// Run the accept loop until the socket is unbound. Errors on accept are
    /// logged and the loop continues — a single bad connection can't bring
    /// down the listener.
    #[cfg(unix)]
    pub async fn run(
        self: Arc<Self>,
        socket_path: PathBuf,
        shutdown: CancellationToken,
    ) -> std::io::Result<()> {
        let _ = tokio::fs::remove_file(&socket_path).await;
        if let Some(parent) = socket_path.parent() {
            let _ = tokio::fs::create_dir_all(parent).await;
        }
        let listener = tokio::net::UnixListener::bind(&socket_path)?;
        let _readiness = ListenerReadinessGuard::new(self.tokens.clone());
        let mut connections = JoinSet::new();
        tracing::info!("[delegation] listening on UDS {}", socket_path.display());
        loop {
            while connections.try_join_next().is_some() {}
            tokio::select! {
                _ = shutdown.cancelled() => {
                    abort_connections(&mut connections).await;
                    return Ok(());
                }
                accepted = listener.accept() => match accepted {
                Ok((mut conn, _)) => {
                    let me = Arc::clone(&self);
                    connections.spawn(async move {
                        if let Err(e) = me.serve_one(&mut conn).await {
                            Self::log_connection_failure(&e);
                        }
                    });
                }
                Err(e) => {
                    tracing::error!("[delegation] accept failed: {e}");
                    // Brief backoff so a persistent accept error doesn't pin a core.
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                }
            }
        }
    }

    /// Windows variant: bind a named pipe and follow Tokio's recommended
    /// accept pattern — wait for a connect, immediately create the *next*
    /// server instance, then hand the connected instance off to a worker.
    /// This keeps a pipe instance available at all times, so clients calling
    /// `ClientOptions::open()` between connections don't see `NotFound`.
    #[cfg(windows)]
    pub async fn run(
        self: Arc<Self>,
        socket_path: PathBuf,
        shutdown: CancellationToken,
    ) -> std::io::Result<()> {
        use tokio::net::windows::named_pipe::ServerOptions;
        let path_str = socket_path.to_string_lossy().to_string();
        let mut server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&path_str)?;
        let _readiness = ListenerReadinessGuard::new(self.tokens.clone());
        let mut connections = JoinSet::new();
        tracing::info!("[delegation] listening on named pipe {path_str}");
        loop {
            while connections.try_join_next().is_some() {}
            let connected = tokio::select! {
                _ = shutdown.cancelled() => {
                    abort_connections(&mut connections).await;
                    return Ok(());
                }
                result = server.connect() => match result {
                    Ok(()) => server,
                    Err(e) => {
                tracing::error!("[delegation] connect failed: {e}");
                // Re-create the instance so the next iteration has a fresh
                // listener; a failed connect leaves the current one unusable.
                server = ServerOptions::new().create(&path_str)?;
                continue;
                    }
                }
            };
            // Re-bind BEFORE serving the current client, so a client that
            // opens during this turn finds a server instance to connect to.
            server = ServerOptions::new().create(&path_str)?;
            let me = Arc::clone(&self);
            connections.spawn(async move {
                let mut conn = connected;
                if let Err(e) = me.serve_one(&mut conn).await {
                    Self::log_connection_failure(&e);
                }
            });
        }
    }

    /// Stream-generic per-connection handler. Exposed so unit tests can drive
    /// it over `tokio::io::duplex` instead of a real socket.
    pub async fn serve_one<C>(self: Arc<Self>, conn: &mut C) -> std::io::Result<()>
    where
        C: AsyncReadExt + AsyncWriteExt + Unpin + Send,
    {
        let msg: BrokerMessage = read_frame(conn).await?;
        match msg {
            BrokerMessage::Status(req) => return self.serve_status(conn, req).await,
            BrokerMessage::Feedback(req) => return self.serve_feedback(conn, req).await,
            BrokerMessage::Ask(req) => return self.serve_ask(conn, req).await,
            BrokerMessage::Channel(req) => return self.serve_channel(conn, req).await,
            BrokerMessage::Browser(req) => return self.serve_browser(conn, req).await,
            BrokerMessage::AudioTranscription(req) => {
                return self.serve_audio_transcription(conn, req).await
            }
            BrokerMessage::AudioTranscriptionQuery(req) => {
                return self.serve_audio_transcription_query(conn, req).await
            }
            immediate => {
                let response = self.process_immediate(immediate).await?;
                write_frame(conn, &response).await?;
            }
        }
        Ok(())
    }

    async fn process_immediate(&self, message: BrokerMessage) -> std::io::Result<BrokerResponse> {
        Ok(match message {
            BrokerMessage::Call(req) => report_response(self.process(req).await)?,
            BrokerMessage::CancelTask(req) => report_response(self.process_cancel_task(req).await)?,
            BrokerMessage::CommitFeedback(req) => {
                if !self.process_commit_feedback(req).await {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "feedback delivery commit rejected",
                    ));
                }
                empty_response()
            }
            BrokerMessage::SessionInfo(req) => {
                session_response(self.process_session_info(req).await)?
            }
            BrokerMessage::SessionHistorySearch(req) => {
                session_history_response(self.process_session_history_search(req).await)?
            }
            BrokerMessage::UserProfile(req) => BrokerResponse {
                outcome: self.process_user_profile(req).await,
            },
            BrokerMessage::MemoryPolicy(req) => {
                memory_admin_response(self.process_memory_policy(req).await)?
            }
            BrokerMessage::MemoryAppend(req) => {
                memory_append_response(self.process_memory_append(req).await)?
            }
            BrokerMessage::MemoryProposal(req) => {
                memory_proposal_response(self.process_memory_proposal(req).await)?
            }
            BrokerMessage::MemoryRecall(req) => {
                memory_recall_response(self.process_memory_recall(req).await)?
            }
            BrokerMessage::MemoryDocumentsRead(req) => {
                memory_documents_read_response(self.process_memory_documents_read(req).await)?
            }
            BrokerMessage::MemoryAdmin(req) => {
                memory_admin_response(self.process_memory_admin(req).await)?
            }
            BrokerMessage::Artifacts(req) => BrokerResponse {
                outcome: self.process_artifacts(req).await,
            },
            BrokerMessage::ArtifactManagement(req) => BrokerResponse {
                outcome: self.process_artifact_management(req).await,
            },
            BrokerMessage::ImageAnalysis(req) => BrokerResponse {
                outcome: self.process_image_analysis(req).await,
            },
            BrokerMessage::Automation(req) => BrokerResponse {
                outcome: self.process_automation(req).await,
            },
            BrokerMessage::CompanionReady(req) => {
                self.tokens.record_companion_ready(req).await;
                empty_response()
            }
            BrokerMessage::Cancel(cancel) => {
                self.process_cancel(cancel).await;
                empty_response()
            }
            _ => unreachable!("streaming broker messages are handled by serve_one"),
        })
    }

    async fn serve_status<C>(&self, conn: &mut C, req: BrokerStatusRequest) -> std::io::Result<()>
    where
        C: AsyncReadExt + AsyncWriteExt + Unpin + Send,
    {
        let status = self.process_status(req);
        tokio::pin!(status);
        let mut probe = [0u8; 1];
        let reports = tokio::select! {
            biased;
            reports = &mut status => reports,
            _ = conn.read(&mut probe) => return Ok(()),
        };
        write_frame(conn, &reports_response(reports)?).await
    }

    async fn serve_feedback<C>(
        &self,
        conn: &mut C,
        req: BrokerFeedbackRequest,
    ) -> std::io::Result<()>
    where
        C: AsyncReadExt + AsyncWriteExt + Unpin + Send,
    {
        let pending = match self.feedback_target(&req).await {
            Some(parent) => self.feedback.read_pending_feedback(&parent).await,
            None => Vec::new(),
        };
        write_frame(conn, &feedback_response(&pending)?).await
    }

    async fn register_ask(&self, req: BrokerAskRequest) -> Option<(String, RegisteredQuestion)> {
        let parent = self.ask_target(&req).await?;
        let registered = self
            .questions
            .register_question(&parent, req.questions)
            .await?;
        if self.tokens.lookup(&req.token).await.is_some() {
            return Some((parent, registered));
        }
        self.questions
            .cancel_question(&parent, &registered.question_id)
            .await;
        None
    }

    /// 仅供已认证的进程内 MCP handler 使用，共用现有会话交互服务。
    pub(crate) fn html_access(&self) -> Arc<dyn SessionQuestionAccess> {
        self.questions.clone()
    }

    async fn serve_ask<C>(&self, conn: &mut C, req: BrokerAskRequest) -> std::io::Result<()>
    where
        C: AsyncReadExt + AsyncWriteExt + Unpin + Send,
    {
        let Some((parent, registered)) = self.register_ask(req).await else {
            return write_frame(conn, &BrokerResponse {
                outcome: serde_json::json!({
                    "error": "interaction_unavailable",
                    "message": "The session already has a pending interaction or is unavailable. This is not a user dismissal; do not assume an answer."
                }),
            }).await;
        };
        self.wait_for_ask(conn, parent, registered).await
    }

    async fn wait_for_ask<C>(
        &self,
        conn: &mut C,
        parent: String,
        registered: RegisteredQuestion,
    ) -> std::io::Result<()>
    where
        C: AsyncReadExt + AsyncWriteExt + Unpin + Send,
    {
        let question_id = registered.question_id;
        let mut answer_rx = registered.answer_rx;
        let mut probe = [0u8; 1];
        let wait_started = std::time::Instant::now();
        let timeout = tokio::time::sleep(ASK_USER_QUESTION_TIMEOUT);
        tokio::pin!(timeout);
        let (outcome, timed_out) = tokio::select! {
            biased;
            answer = &mut answer_rx => (answer.ok(), false),
            _ = conn.read(&mut probe) => {
                self.questions.cancel_question(&parent, &question_id).await;
                return Ok(());
            },
            _ = &mut timeout => timeout_question_answer(&mut answer_rx),
        };
        if timed_out {
            log_question_timeout(&parent, &question_id, wait_started);
            self.questions.cancel_question(&parent, &question_id).await;
        }
        let response = if timed_out {
            ask_timeout_response()?
        } else {
            match outcome {
                Some(outcome) => {
                    let status = if outcome.declined {
                        "declined"
                    } else {
                        "answered"
                    };
                    ask_response(&outcome, status, None)?
                }
                None => ask_canceled_response()?,
            }
        };
        write_frame(conn, &response).await
    }

    async fn serve_browser<C>(&self, conn: &mut C, req: BrokerBrowserRequest) -> std::io::Result<()>
    where
        C: AsyncReadExt + AsyncWriteExt + Unpin + Send,
    {
        let cancellation = CancellationToken::new();
        let operation = self.process_browser(req, cancellation.clone());
        tokio::pin!(operation);
        let mut probe = [0u8; 1];
        let outcome = tokio::select! {
            biased;
            outcome = &mut operation => Some(outcome),
            _ = conn.read(&mut probe) => None,
        };
        let Some(outcome) = outcome else {
            cancellation.cancel();
            let _ = operation.await;
            return Ok(());
        };
        write_frame(conn, &BrokerResponse { outcome }).await
    }

    async fn serve_audio_transcription<C>(
        &self,
        conn: &mut C,
        req: BrokerAudioTranscriptionRequest,
    ) -> std::io::Result<()>
    where
        C: AsyncReadExt + AsyncWriteExt + Unpin + Send,
    {
        let operation = self.process_audio_transcription(req);
        tokio::pin!(operation);
        let mut probe = [0u8; 1];
        let outcome = tokio::select! {
            biased;
            outcome = &mut operation => outcome,
            _ = conn.read(&mut probe) => return Ok(()),
        };
        write_frame(conn, &BrokerResponse { outcome }).await
    }

    async fn serve_audio_transcription_query<C>(
        &self,
        conn: &mut C,
        req: BrokerAudioTranscriptionQueryRequest,
    ) -> std::io::Result<()>
    where
        C: AsyncReadExt + AsyncWriteExt + Unpin + Send,
    {
        let operation = self.process_audio_transcription_query(req);
        tokio::pin!(operation);
        let mut probe = [0u8; 1];
        let outcome = tokio::select! {
            biased;
            outcome = &mut operation => outcome,
            _ = conn.read(&mut probe) => return Ok(()),
        };
        write_frame(conn, &BrokerResponse { outcome }).await
    }

    /// Validate the token, resolve the caller's parent connection/conversation,
    /// and query the status of every requested task id (optionally blocking per
    /// the wire `wait_ms`: omitted → immediate snapshot, explicit `0` → block
    /// until a task is terminal, a positive value → bounded long-poll clamped to
    /// [`STATUS_WAIT_MAX_MS`]). Backs the `get_delegation_status` tool. Returns
    /// one report per requested id, in request order. An invalid token reports
    /// `Unknown` for each id — the caller can't usefully distinguish it from a
    /// genuinely unknown task, and we don't leak which.
    async fn process_status(&self, req: BrokerStatusRequest) -> Vec<DelegationTaskReport> {
        let Some(entry) = self.tokens.lookup(&req.token).await else {
            return req.task_ids.iter().map(|id| unknown_report(id)).collect();
        };
        let parent_conversation_id = self
            .parent_lookup
            .current_conversation_id(&entry.parent_connection_id)
            .await;
        // Map the wire `wait_ms` to a wait mode: omitted → immediate poll, an
        // explicit `0` → block with no timeout (long-running children), any
        // positive value → bounded long-poll clamped to the hard ceiling.
        let wait = match req.wait_ms {
            None => StatusWait::Immediate,
            Some(0) => StatusWait::Infinite,
            Some(ms) => StatusWait::Bounded(ms.min(STATUS_WAIT_MAX_MS)),
        };
        self.broker
            .get_tasks_status(
                &entry.parent_connection_id,
                parent_conversation_id,
                &req.task_ids,
                wait,
            )
            .await
    }

    /// Validate the token, resolve the caller's parent, and cancel the task.
    /// Backs the `cancel_delegation` tool.
    async fn process_cancel_task(&self, req: BrokerCancelTaskRequest) -> DelegationTaskReport {
        let Some(entry) = self.tokens.lookup(&req.token).await else {
            return unknown_report(&req.task_id);
        };
        let parent_conversation_id = self
            .parent_lookup
            .current_conversation_id(&entry.parent_connection_id)
            .await;
        let Some(_mutation) = self
            .tokens
            .acquire_mutation_commit(&req.token, &entry)
            .await
        else {
            return unknown_report(&req.task_id);
        };
        self.broker
            .cancel_task_by_id(
                &entry.parent_connection_id,
                parent_conversation_id,
                &req.task_id,
            )
            .await
    }

    async fn process_image_analysis(&self, req: BrokerImageAnalysisRequest) -> Value {
        let Some(entry) = self.tokens.lookup(&req.token).await else {
            return serde_json::json!({
                "error": "The image analysis session is unavailable.",
                "code": "image_analysis_session_missing",
            });
        };
        let Some(_mutation) = self
            .tokens
            .acquire_mutation_commit(&req.token, &entry)
            .await
        else {
            return serde_json::json!({
                "error": "The image analysis session is unavailable.",
                "code": "image_analysis_session_missing",
            });
        };
        self.image_analysis
            .analyze(&entry.parent_connection_id, req)
            .await
    }

    async fn process_browser(
        &self,
        req: BrokerBrowserRequest,
        request_cancellation: CancellationToken,
    ) -> Value {
        let Some(browser) = &self.browser else {
            return browser_unavailable("BROWSER_UNSUPPORTED_RUNTIME");
        };
        let Some(entry) = self.tokens.lookup(&req.token).await else {
            return browser_unavailable("BROWSER_SESSION_UNAVAILABLE");
        };
        let conversation_id = self
            .parent_lookup
            .current_conversation_id(&entry.parent_connection_id)
            .await;
        let Some(turn_generation) = self
            .parent_lookup
            .current_turn_generation(&entry.parent_connection_id)
            .await
        else {
            return browser_unavailable("BROWSER_SESSION_UNAVAILABLE");
        };
        let cancellation = request_cancellation.child_token();
        let bridged = cancellation.clone();
        let session_cancellation = entry.cancellation.clone();
        let bridge = tokio::spawn(async move {
            session_cancellation.cancelled().await;
            bridged.cancel();
        });
        let _mutation = if browser_operation_mutates(&req.tool, &req.input) {
            match self
                .tokens
                .acquire_mutation_commit(&req.token, &entry)
                .await
            {
                Some(lease) => Some(lease),
                None => {
                    bridge.abort();
                    return browser_unavailable("BROWSER_SESSION_UNAVAILABLE");
                }
            }
        } else {
            None
        };
        let outcome = browser
            .execute_agent_tool(crate::browser::BrowserAgentToolCall {
                identity: crate::browser::BrowserAgentIdentity {
                    connection_id: entry.parent_connection_id,
                    conversation_id,
                    turn_generation,
                },
                tool: req.tool,
                input: req.input,
                cancellation,
            })
            .await;
        bridge.abort();
        outcome
    }

    async fn process_audio_transcription(&self, req: BrokerAudioTranscriptionRequest) -> Value {
        let Some(entry) = self.tokens.lookup(&req.token).await else {
            return self.audio_session_missing();
        };
        let Some(_mutation) = self
            .tokens
            .acquire_mutation_commit(&req.token, &entry)
            .await
        else {
            return self.audio_session_missing();
        };
        self.audio_transcription
            .transcribe(&entry.working_dir, req)
            .await
    }

    async fn process_audio_transcription_query(
        &self,
        req: BrokerAudioTranscriptionQueryRequest,
    ) -> Value {
        if self.tokens.lookup(&req.token).await.is_none() {
            return self.audio_session_missing();
        }
        self.audio_transcription.query(req).await
    }

    async fn process_automation(&self, mut req: ScheduledTaskRequest) -> Value {
        if req.session_token.is_none()
            && (matches!(
                req.operation,
                ScheduledTaskOperation::ListBots
                    | ScheduledTaskOperation::CreateBot
                    | ScheduledTaskOperation::CreateBotGroup
                    | ScheduledTaskOperation::ManageBots
            ) || req.input.get("bot_target").is_some()
                || req.input.pointer("/patch/bot_target").is_some())
        {
            return serde_json::json!({ "error": "INVALID_SESSION" });
        }
        let has_session = req.session_token.is_some();
        let mut current_conversation = None;
        let _mutation = match req.session_token.take() {
            Some(token) => {
                let Some(entry) = self.tokens.lookup(&token).await else {
                    return serde_json::json!({ "error": "INVALID_SESSION" });
                };
                if entry.bot_member {
                    return serde_json::json!({ "error": "INVALID_SESSION" });
                }
                if matches!(req.operation, ScheduledTaskOperation::ManageBots) {
                    current_conversation = self
                        .parent_lookup
                        .current_conversation_id(&entry.parent_connection_id)
                        .await;
                }
                if automation_operation_mutates(req.operation) {
                    match self.tokens.acquire_mutation_commit(&token, &entry).await {
                        Some(lease) => Some(lease),
                        None => return serde_json::json!({ "error": "INVALID_SESSION" }),
                    }
                } else {
                    None
                }
            }
            None => None,
        };
        self.automation
            .execute(req, (has_session, current_conversation))
            .await
            .unwrap_or_else(|error| serde_json::json!({ "error": error }))
    }

    /// Keep an invalid launch token indistinguishable from a disconnected host
    /// session without exposing the per-launch token or workspace details.
    fn audio_session_missing(&self) -> Value {
        crate::acp::delegation::audio_tool::error_result(
            "audio_transcription_session_missing",
            "The audio transcription session is unavailable.",
        )
    }

    /// Validate the token and resolve the `check_user_feedback` target: the
    /// caller's parent connection id. `None` on an invalid token — the LLM can't
    /// usefully distinguish "no notes" from "bad token", and we don't leak which.
    async fn feedback_target(&self, req: &BrokerFeedbackRequest) -> Option<String> {
        let entry = self.tokens.lookup(&req.token).await?;
        Some(entry.parent_connection_id)
    }

    /// Validate the token and resolve the `ask_user_question` target: the
    /// caller's parent connection id. `None` on an invalid token — the LLM gets
    /// a `declined` outcome (proceed with judgment), and we don't leak which.
    async fn ask_target(&self, req: &BrokerAskRequest) -> Option<String> {
        let entry = self.tokens.lookup(&req.token).await?;
        Some(entry.parent_connection_id)
    }

    /// Mark the named feedback notes delivered, after the companion confirms it
    /// returned them to the agent. Token-scoped to the parent connection. Unknown
    /// tokens are dropped (no LLM on the receiving end to react).
    async fn process_commit_feedback(&self, req: BrokerCommitFeedbackRequest) -> bool {
        let Some(entry) = self.tokens.lookup(&req.token).await else {
            return false;
        };
        let Some(_mutation) = self
            .tokens
            .acquire_mutation_commit(&req.token, &entry)
            .await
        else {
            return false;
        };
        self.feedback
            .commit_feedback_delivered(&entry.parent_connection_id, req.ids)
            .await;
        true
    }

    /// Validate token + dispatch cancel to the broker. Unknown tokens and
    /// parent-mismatched cancels are silently dropped — there's no LLM on
    /// the receiving end of this method to react to errors.
    async fn process_cancel(&self, cancel: BrokerCancelRequest) {
        let Some(entry) = self.tokens.lookup(&cancel.token).await else {
            return;
        };
        let reason = cancel
            .reason
            .unwrap_or_else(|| "mcp client canceled".into());
        self.broker
            .cancel_by_external_handle(&entry.parent_connection_id, &cancel.external_handle, reason)
            .await;
        if entry.cancellation.is_cancelled() {
            self.broker
                .drop_pending_tool_calls_for_parent(&entry.parent_connection_id)
                .await;
        }
    }

    /// Validate the token and resolve the `get_session_info` target. An invalid
    /// token yields a `found:false` outcome (the LLM can't usefully distinguish it
    /// from a deleted session, and we don't leak which).
    ///
    /// SCOPE (deliberate, user-confirmed): the lookup is by iyw-claw conversation id
    /// and is intentionally NOT scoped to the caller's parent connection or to the
    /// session ids actually referenced in the prompt — any non-deleted session
    /// resolves. This is sound in iyw-claw's single-tenant trust model: there is no
    /// per-user isolation anywhere (desktop is one local user; server mode shares
    /// one `IYW_CLAW_TOKEN` + one data dir across an operator's devices), the user can
    /// already open every session in the UI, and the agent already has full
    /// filesystem access to every agent's raw session files via its own tools — so
    /// reading session metadata by id is strictly less capability than the agent
    /// already holds, not an escalation. The token gate above still prevents an
    /// unrelated process from reaching the broker at all.
    async fn process_session_info(&self, req: BrokerSessionRequest) -> SessionInfo {
        if self.tokens.lookup(&req.token).await.is_none() {
            return SessionInfo::not_found(req.session_id);
        }
        self.session_info
            .resolve(req.session_id, req.max_messages.unwrap_or(0))
            .await
    }

    async fn process_session_history_search(
        &self,
        req: BrokerSessionHistorySearchRequest,
    ) -> crate::acp::session_info::SessionHistorySearch {
        let Some(_entry) = self.tokens.lookup(&req.token).await else {
            return crate::acp::session_info::SessionHistorySearch::unavailable(req.query);
        };
        self.session_info
            .search(
                &req.query,
                req.limit
                    .unwrap_or(crate::acp::session_info::MAX_SESSION_HISTORY_RESULTS),
            )
            .await
    }

    /// Authenticate the launch token and enforce the connection's captured
    /// memory-write permission before calling the append-only backend service.
    async fn process_memory_append(
        &self,
        req: BrokerMemoryAppendRequest,
    ) -> Result<UserMemoryAppendResult, String> {
        let content_chars = req.content.chars().count();
        let Some(entry) = self.tokens.lookup(&req.token).await else {
            log_memory_unavailable("append", "unknown_token", content_chars);
            return Err("User memory update is unavailable for this session.".into());
        };
        if let Err(error) = require_memory_policy(&entry) {
            log_memory_unavailable("append", "memory_policy_required", content_chars);
            return Err(error);
        }
        entry
            .memory_turn_tracker
            .record_call(crate::acp::memory_turn::MemoryCapabilityCall::Append);
        if !entry.memory_write_enabled {
            log_memory_unavailable("append", "capability_disabled", content_chars);
            return Err("User memory update is unavailable for this session.".into());
        }
        let Some(_mutation) = self
            .tokens
            .acquire_mutation_commit(&req.token, &entry)
            .await
        else {
            log_memory_unavailable("append", "authority_revoked", content_chars);
            return Err("User memory update is unavailable for this session.".into());
        };
        require_memory_login(entry.memory_login_epoch)?;
        let result = self
            .user_memory
            .append_agent_memory_authorized(AgentMemoryAppend {
                content: req.content,
                agent_type: entry.agent_type,
            })
            .await;
        log_memory_append_result(&entry, content_chars, &result);
        result.map_err(|error| error.message)
    }

    async fn process_memory_policy(&self, req: BrokerMemoryPolicyRequest) -> Result<Value, String> {
        let entry = self
            .tokens
            .lookup(&req.token)
            .await
            .ok_or_else(|| "Memory policy is unavailable for this session.".to_string())?;
        let nonce = entry
            .memory_turn_tracker
            .active_nonce()
            .ok_or_else(|| "Memory policy is unavailable without an active turn.".to_string())?;
        entry
            .memory_policy_loaded_nonce
            .store(nonce, std::sync::atomic::Ordering::Release);
        entry
            .memory_turn_tracker
            .record_call(crate::acp::memory_turn::MemoryCapabilityCall::Policy);
        tracing::info!(
            target: "user_memory",
            turn_nonce = nonce,
            revision = crate::user_memory::MEMORY_POLICY_REVISION,
            digest = crate::user_memory::memory_policy_digest(),
            source = "direct_policy_tool",
            "memory policy loaded for current turn"
        );
        Ok(serde_json::json!({
            "revision": crate::user_memory::MEMORY_POLICY_REVISION,
            "digest": crate::user_memory::memory_policy_digest(),
            "reference": crate::user_memory::MEMORY_POLICY_REFERENCE,
            "summary": crate::user_memory::MEMORY_POLICY_SUMMARY,
            "document": crate::user_memory::MEMORY_POLICY_DOCUMENT,
            "turnNonce": nonce,
        }))
    }

    /// Authenticate proposal capability and derive all provenance from the
    /// launch token entry. The companion supplies only content and signal.
    async fn process_memory_proposal(
        &self,
        req: BrokerMemoryProposalRequest,
    ) -> Result<BrokerMemoryProposalResult, String> {
        let unavailable = || "User memory proposal is unavailable for this session.".to_string();
        let content_chars = req.content.chars().count();
        let entry = self.tokens.lookup(&req.token).await.ok_or_else(|| {
            log_memory_unavailable("proposal", "unknown_token", content_chars);
            unavailable()
        })?;
        if let Err(error) = require_memory_policy(&entry) {
            log_memory_unavailable("proposal", "memory_policy_required", content_chars);
            return Err(error);
        }
        entry
            .memory_turn_tracker
            .record_call(crate::acp::memory_turn::MemoryCapabilityCall::Propose);
        if !entry.memory_proposal_enabled {
            log_memory_unavailable("proposal", "capability_disabled", content_chars);
            return Err(unavailable());
        }
        let turn_nonce = entry.memory_turn_tracker.active_nonce().ok_or_else(|| {
            log_memory_unavailable("proposal", "turn_inactive", content_chars);
            unavailable()
        })?;
        let _mutation = self
            .tokens
            .acquire_mutation_commit(&req.token, &entry)
            .await
            .ok_or_else(|| {
                log_memory_unavailable("proposal", "authority_revoked", content_chars);
                unavailable()
            })?;
        require_memory_login(entry.memory_login_epoch)?;
        let turn_tracker = entry.memory_turn_tracker.clone();
        let result = self
            .user_memory
            .propose_agent_memory_authorized_with_lease(
                AgentMemoryProposal {
                    content: req.content,
                    signal: req.signal,
                },
                CandidateObservationSource {
                    agent_type: entry.agent_type,
                    opaque_source_id: entry.opaque_source_id.clone(),
                    turn_nonce,
                },
                move || turn_tracker.acquire_commit_lease(turn_nonce),
            )
            .await;
        log_memory_proposal_result(&entry, content_chars, &result);
        let result = result.map_err(|error| error.message)?;
        Ok(BrokerMemoryProposalResult {
            observation_added: result.observation_added,
            status: result.candidate.status,
            observation_count: result.candidate.observation_count,
            confirmation_recommended: result.confirmation_recommended,
        })
    }

    /// Authenticate the independent read capability and query the host-owned
    /// current view. Scope comes only from the launch token; the request has no
    /// path, workspace, conversation, or provider selector.
    async fn process_memory_recall(
        &self,
        req: BrokerMemoryRecallRequest,
    ) -> Result<crate::user_memory::UserMemoryRecallResult, String> {
        let entry = self.tokens.lookup(&req.token).await.ok_or_else(|| {
            log_memory_unavailable("recall", "unknown_token", req.query.chars().count());
            "User memory recall is unavailable for this session.".to_string()
        })?;
        if let Err(error) = require_memory_policy(&entry) {
            log_memory_unavailable(
                "recall",
                "memory_policy_required",
                req.query.chars().count(),
            );
            return Err(error);
        }
        entry
            .memory_turn_tracker
            .record_call(crate::acp::memory_turn::MemoryCapabilityCall::Recall);
        if !entry.memory_recall_enabled {
            log_memory_unavailable("recall", "capability_disabled", req.query.chars().count());
            return Err("User memory recall is unavailable for this session.".to_string());
        }
        let turn_nonce = entry.memory_turn_tracker.active_nonce();
        let conversation_id = self
            .parent_lookup
            .current_conversation_id(&entry.parent_connection_id)
            .await;
        require_memory_login(entry.memory_login_epoch)?;
        let result = self
            .user_memory
            .recall(
                UserMemoryRecallRequest {
                    query: req.query,
                    limit: req.limit,
                },
                crate::user_memory::UserMemoryRecallScope::from_workspace_key(
                    entry.memory_workspace_key,
                ),
            )
            .await
            .map_err(|error| error.message)?;
        require_memory_login(entry.memory_login_epoch)?;
        match self.user_memory.recalled_versions(&result).await {
            Ok(versions) => {
                if let Err(error) = self
                    .user_memory
                    .record_recall_delivery(versions, (conversation_id, turn_nonce))
                    .await
                {
                    tracing::warn!(code = ?error.code, "[memory-recall] delivery receipt unavailable");
                }
            }
            Err(error) => {
                tracing::warn!(code = ?error.code, "[memory-recall] version capture unavailable")
            }
        }
        require_memory_login(entry.memory_login_epoch)?;
        Ok(result)
    }

    async fn process_memory_documents_read(
        &self,
        req: BrokerMemoryDocumentsReadRequest,
    ) -> Result<crate::user_memory::UserMemoryDocumentsReadResult, String> {
        let entry = self.tokens.lookup(&req.token).await.ok_or_else(|| {
            log_memory_document_read_unavailable("unknown_token", req.documents.len());
            "User memory document read is unavailable for this session.".to_string()
        })?;
        if let Err(error) = require_memory_policy(&entry) {
            log_memory_document_read_unavailable("memory_policy_required", req.documents.len());
            return Err(error);
        }
        entry
            .memory_turn_tracker
            .record_call(crate::acp::memory_turn::MemoryCapabilityCall::ReadDocuments);
        if !entry.memory_documents_read_enabled {
            log_memory_document_read_unavailable("capability_disabled", req.documents.len());
            return Err("User memory document read is unavailable for this session.".to_string());
        }
        let result = self
            .user_memory
            .read_documents_for_agent(&req.documents)
            .await;
        require_memory_login(entry.memory_login_epoch)?;
        match &result {
            Ok(_) => tracing::info!(
                target: "user_memory",
                document_count = req.documents.len(),
                "agent read current user memory documents"
            ),
            Err(error) => tracing::warn!(
                target: "user_memory",
                document_count = req.documents.len(),
                error_code = ?error.code,
                message = %error.message,
                "agent user memory document read failed"
            ),
        }
        result.map_err(|error| error.message)
    }

    async fn process_memory_admin(&self, req: BrokerMemoryAdminRequest) -> Result<Value, String> {
        let Some(entry) = self.tokens.lookup(&req.token).await else {
            return Err("User memory administration is unavailable for this session.".into());
        };
        if let Err(error) = require_memory_policy(&entry) {
            return Err(error);
        }
        if !entry.memory_management_enabled || !MEMORY_ADMIN_TOOLS.contains(&req.tool.as_str()) {
            return Err("User memory administration is unavailable for this session.".into());
        }
        match req.tool.as_str() {
            "get_user_memory_maintenance" => self.admin_memory_maintenance(req.input).await,
            "resolve_user_memory_review" => {
                self.admin_memory_review(req.token, entry, req.input).await
            }
            "list_user_memory_candidates" => self.admin_list(req.input).await,
            "resolve_user_memory_candidate" => {
                self.admin_resolve(req.token, entry, req.input).await
            }
            "delete_user_memory_candidate" => self.admin_delete(req.token, entry, req.input).await,
            "get_user_memory_harvest_status" => self.admin_harvest_status().await,
            "rescan_user_memory_harvest" => self.admin_rescan(req.token, entry, req.input).await,
            "rebuild_user_memory_candidate_index" => {
                self.admin_rebuild(req.token, entry, req.input).await
            }
            "get_user_memory_settings" => self.admin_settings().await,
            "update_user_memory_documents" => {
                self.admin_update_documents(req.token, entry, req.input)
                    .await
            }
            "correct_user_memory" => self.admin_correct(req.token, entry, req.input).await,
            "retire_user_memory" => self.admin_retire(req.token, entry, req.input).await,
            _ => unreachable!(),
        }
    }

    async fn admin_list(&self, input: Value) -> Result<Value, String> {
        let request = serde_json::from_value(input)
            .map_err(|error| format!("invalid candidate list arguments: {error}"))?;
        let result = crate::commands::user_memory::list_user_memory_candidates_core(
            &self.user_memory,
            request,
        )
        .await
        .map_err(|error| error.message)?;
        Self::serialize_memory_admin(result)
    }

    async fn admin_resolve(
        &self,
        token: String,
        entry: TokenEntry,
        input: Value,
    ) -> Result<Value, String> {
        Self::ensure_memory_admin_mutation(&entry)?;
        let request = serde_json::from_value(input)
            .map_err(|error| format!("invalid candidate resolution arguments: {error}"))?;
        let _mutation = self.acquire_memory_admin_mutation(&token, &entry).await?;
        let result = crate::commands::user_memory::resolve_user_memory_candidate_core(
            &self.user_memory,
            request,
        )
        .await
        .map_err(|error| error.message)?;
        Self::serialize_memory_admin(result)
    }

    async fn admin_delete(
        &self,
        token: String,
        entry: TokenEntry,
        input: Value,
    ) -> Result<Value, String> {
        Self::ensure_memory_admin_mutation(&entry)?;
        let request = serde_json::from_value(input)
            .map_err(|error| format!("invalid candidate delete arguments: {error}"))?;
        let _mutation = self.acquire_memory_admin_mutation(&token, &entry).await?;
        let result = crate::commands::user_memory::delete_user_memory_candidate_core(
            &self.user_memory,
            request,
        )
        .await
        .map_err(|error| error.message)?;
        Self::serialize_memory_admin(result)
    }

    async fn admin_harvest_status(&self) -> Result<Value, String> {
        let result =
            crate::commands::user_memory::get_user_memory_harvest_status_core(&self.user_memory)
                .await
                .map_err(|error| error.message)?;
        Self::serialize_memory_admin(result)
    }

    async fn admin_rescan(
        &self,
        token: String,
        entry: TokenEntry,
        input: Value,
    ) -> Result<Value, String> {
        let execute = input
            .get("execute")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let _mutation = self
            .maybe_memory_admin_mutation(&token, &entry, execute)
            .await?;
        let result = crate::commands::user_memory::rescan_user_memory_harvest_core(
            Arc::clone(&self.user_memory),
            execute,
        )
        .await
        .map_err(|error| error.message)?;
        Self::serialize_memory_admin(result)
    }

    async fn admin_rebuild(
        &self,
        token: String,
        entry: TokenEntry,
        input: Value,
    ) -> Result<Value, String> {
        let execute = input
            .get("execute")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let _mutation = self
            .maybe_memory_admin_mutation(&token, &entry, execute)
            .await?;
        let result = crate::commands::user_memory::rebuild_user_memory_candidate_index_core(
            &self.user_memory,
            execute,
        )
        .await
        .map_err(|error| error.message)?;
        Self::serialize_memory_admin(result)
    }

    async fn admin_settings(&self) -> Result<Value, String> {
        let result = self
            .user_memory
            .settings_snapshot()
            .await
            .map_err(|error| error.message)?;
        Ok(Self::safe_memory_settings(&result))
    }

    async fn admin_update_documents(
        &self,
        token: String,
        entry: TokenEntry,
        input: Value,
    ) -> Result<Value, String> {
        Self::ensure_memory_admin_mutation(&entry)?;
        let request = serde_json::from_value(input)
            .map_err(|error| format!("invalid memory document update arguments: {error}"))?;
        let _mutation = self.acquire_memory_admin_mutation(&token, &entry).await?;
        let result = self
            .user_memory
            .update(request)
            .await
            .map_err(|error| error.message)?;
        Ok(serde_json::json!({ "settings": Self::safe_memory_settings(&result) }))
    }

    async fn admin_correct(
        &self,
        token: String,
        entry: TokenEntry,
        input: Value,
    ) -> Result<Value, String> {
        Self::ensure_memory_admin_mutation(&entry)?;
        let request = serde_json::from_value(input)
            .map_err(|error| format!("invalid memory correction arguments: {error}"))?;
        let _mutation = self.acquire_memory_admin_mutation(&token, &entry).await?;
        let result =
            crate::commands::user_memory::correct_user_memory_core(&self.user_memory, request)
                .await
                .map_err(|error| error.message)?;
        Self::serialize_memory_admin(result)
    }

    async fn admin_retire(
        &self,
        token: String,
        entry: TokenEntry,
        input: Value,
    ) -> Result<Value, String> {
        Self::ensure_memory_admin_mutation(&entry)?;
        let request = serde_json::from_value(input)
            .map_err(|error| format!("invalid memory retirement arguments: {error}"))?;
        let _mutation = self.acquire_memory_admin_mutation(&token, &entry).await?;
        let scope = crate::user_memory::UserMemoryRecallScope::from_workspace_key(
            entry.memory_workspace_key.clone(),
        );
        let result = self
            .user_memory
            .retire_memory(request, scope)
            .await
            .map_err(|error| error.message)?;
        Self::serialize_memory_admin(result)
    }

    async fn acquire_memory_admin_mutation(
        &self,
        token: &str,
        entry: &TokenEntry,
    ) -> Result<MutationLease, String> {
        let lease = self.tokens
            .acquire_mutation_commit(token, entry)
            .await
            .ok_or_else(|| "User memory administration authority was revoked.".to_string())?;
        require_memory_login(entry.memory_login_epoch)?;
        Ok(lease)
    }

    async fn maybe_memory_admin_mutation(
        &self,
        token: &str,
        entry: &TokenEntry,
        execute: bool,
    ) -> Result<Option<MutationLease>, String> {
        if !execute {
            return Ok(None);
        }
        Self::ensure_memory_admin_mutation(entry)?;
        self.acquire_memory_admin_mutation(token, entry)
            .await
            .map(Some)
    }

    fn safe_memory_settings(settings: &crate::user_memory::UserMemorySettingsSnapshot) -> Value {
        let documents = settings
            .documents
            .iter()
            .map(|(id, document)| {
                (
                    format!("{id:?}").to_ascii_lowercase(),
                    serde_json::json!({
                        "enabled": document.enabled,
                        "readable": document.readable,
                        "readonly": document.readonly,
                    }),
                )
            })
            .collect::<serde_json::Map<_, _>>();
        serde_json::json!({
            "enabled": settings.enabled,
            "agentWriteEnabled": settings.agent_write_enabled,
            "inheritToSubagents": settings.inherit_to_subagents,
            "revision": settings.revision,
            "availability": {
                "available": settings.availability.available,
                "reason": settings.availability.reason,
            },
            "candidateDiagnostic": {
                "available": settings.candidate_diagnostic.available,
                "reason": settings.candidate_diagnostic.reason,
            },
            "candidateCounts": settings.candidate_counts,
            "companionHealth": {
                "status": settings.companion_health.status,
                "reason": settings.companion_health.reason,
            },
            "recallIndex": settings.recall_index_status.as_ref().map(|status| serde_json::json!({
                "status": status.status,
                "indexGeneration": status.index_generation,
                "indexedAt": status.indexed_at,
                "ftsUnicodeStatus": status.fts_unicode_status,
                "ftsTrigramStatus": status.fts_trigram_status,
                "lastError": status.last_error,
            })),
            "documents": documents,
        })
    }

    fn ensure_memory_admin_mutation(entry: &TokenEntry) -> Result<(), String> {
        if entry.memory_management_enabled {
            Ok(())
        } else {
            Err("User memory administration writes are disabled for this session.".into())
        }
    }

    fn serialize_memory_admin<T: serde::Serialize>(value: T) -> Result<Value, String> {
        serde_json::to_value(value).map_err(|error| error.to_string())
    }

    async fn process_user_profile(&self, req: BrokerUserProfileRequest) -> Value {
        if self.tokens.lookup(&req.token).await.is_none() {
            return serde_json::json!({
                "status": "profile_unavailable",
                "errorCode": "invalid_session"
            });
        }
        self.user_profile.current_profile().await
    }

    async fn process_artifacts(&self, mut req: BrokerArtifactsRequest) -> Value {
        if let Err(error) = req.notification.validate() {
            return serde_json::json!({"accepted": [], "rejected": [], "error": error});
        }
        let Some(entry) = self.tokens.lookup(&req.token).await else {
            return serde_json::json!({
                "accepted": [],
                "rejected": req.files.into_iter().map(|path| serde_json::json!({
                    "path": path,
                    "reason": "invalid_session"
                })).collect::<Vec<_>>()
            });
        };
        let Some(conversation_id) = self
            .parent_lookup
            .current_conversation_id(&entry.parent_connection_id)
            .await
        else {
            return serde_json::json!({
                "accepted": [],
                "rejected": req.files.into_iter().map(|path| serde_json::json!({
                    "path": path,
                    "reason": "session_not_ready"
                })).collect::<Vec<_>>()
            });
        };
        let Some(_mutation) = self
            .tokens
            .acquire_mutation_commit(&req.token, &entry)
            .await
        else {
            return serde_json::json!({
                "accepted": [],
                "rejected": req.files.into_iter().map(|path| serde_json::json!({
                    "path": path,
                    "reason": "invalid_session"
                })).collect::<Vec<_>>()
            });
        };
        let mut result = self.artifacts
            .register_task_artifacts(
                &entry.parent_connection_id,
                conversation_id,
                self.parent_lookup
                    .current_assistant_message_id(&entry.parent_connection_id)
                    .await,
                self.parent_lookup
                    .current_turn_generation(&entry.parent_connection_id)
                    .await,
                &entry.working_dir,
                req.files,
                req.display_names,
            )
            .await;
        let caller = super::channel_listener::channel_caller(&entry);
        result["notification"] = self.channel_tools
            .notify_artifacts(caller, &result, req.notification).await;
        result
    }
    async fn process(&self, req: BrokerRequest) -> DelegationTaskReport {
        // 1. Token + parent_connection_id consistency check. Treat both as
        //    "canceled" since the LLM can't usefully react to either —
        //    the parent has either been torn down or is impersonating.
        let entry = match self.tokens.lookup(&req.token).await {
            Some(entry) => entry,
            None => return cancel("invalid token"),
        };
        if entry.parent_connection_id != req.parent_connection_id {
            return cancel("token does not match parent connection");
        }

        // 2. Resolve the parent's current conversation. Without one the
        //    broker can't link the child row to the parent.
        let parent_conversation_id = match self
            .parent_lookup
            .current_conversation_id(&req.parent_connection_id)
            .await
        {
            Some(id) => id,
            None => return cancel("parent has no active conversation"),
        };

        // 3. Parse the delegate_to_agent arguments. Schema validation lives
        //    on the LLM side; we only enforce what the broker can't.
        let agent_type = match req.input.get("agent_type").and_then(|v| v.as_str()) {
            Some(raw) => match parse_agent_type(raw) {
                Some(t) => t,
                None => return invalid_agent_type(raw),
            },
            None => return invalid_agent_type(""),
        };
        let task = match req.input.get("task").and_then(|v| v.as_str()) {
            Some(s) if !s.trim().is_empty() => s.to_string(),
            _ => {
                return report_failed("invalid_task", "missing or empty task");
            }
        };
        // The `working_dir` the LLM explicitly passed (before defaulting),
        // used by the broker's correlation key. `None` when omitted —
        // symmetric with the ACP `raw_input`, which also omits it then.
        let requested_working_dir = req
            .input
            .get("working_dir")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let working_dir = requested_working_dir
            .clone()
            .or_else(|| Some(entry.working_dir.to_string_lossy().to_string()));

        let delegation_req = DelegationRequest {
            parent_connection_id: req.parent_connection_id,
            parent_conversation_id,
            parent_tool_use_id: req.parent_tool_use_id,
            agent_type,
            task,
            working_dir,
            requested_working_dir,
            external_handle: req.external_handle,
        };
        let Some(_mutation) = self
            .tokens
            .acquire_mutation_commit(&req.token, &entry)
            .await
        else {
            return cancel("authority revoked before delegation commit");
        };
        self.broker.start_delegation(delegation_req).await
    }
}

fn timeout_question_answer<T>(
    answer_rx: &mut tokio::sync::oneshot::Receiver<T>,
) -> (Option<T>, bool) {
    answer_rx.close();
    match answer_rx.try_recv() {
        Ok(answer) => (Some(answer), false),
        Err(_) => (None, true),
    }
}

fn log_question_timeout(parent: &str, question_id: &str, started: std::time::Instant) {
    tracing::warn!(
        parent_connection_id = %parent,
        question_id,
        timeout_seconds = ASK_USER_QUESTION_TIMEOUT.as_secs(),
        elapsed_ms = started.elapsed().as_millis(),
        "[delegation] ask_user_question timed out without an answer"
    );
}

async fn abort_connections(connections: &mut JoinSet<()>) {
    connections.abort_all();
    while connections.join_next().await.is_some() {}
}

/// Serialize a [`DelegationTaskReport`] into a [`BrokerResponse`] for the wire.
/// Used by the `Call` / `CancelTask` arms, which each resolve to one report.
fn empty_response() -> BrokerResponse {
    BrokerResponse {
        outcome: Value::Null,
    }
}

fn report_response(report: DelegationTaskReport) -> std::io::Result<BrokerResponse> {
    Ok(BrokerResponse {
        outcome: serde_json::to_value(&report).map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, format!("encode: {e}"))
        })?,
    })
}

/// Serialize a batch of [`DelegationTaskReport`]s into a `{ "tasks": [..] }`
/// envelope for the `Status` arm. The companion reads this back and renders it
/// uniformly as a `{ "tasks": [..] }` result — one entry per requested id,
/// whether the poll asked for a single id or a whole fan-out.
fn reports_response(reports: Vec<DelegationTaskReport>) -> std::io::Result<BrokerResponse> {
    Ok(BrokerResponse {
        outcome: serde_json::json!({
            "tasks": serde_json::to_value(&reports).map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, format!("encode: {e}"))
            })?,
        }),
    })
}

/// Serialize the pending feedback notes into a
/// `{ "count": N, "feedback": [..], "_commit_ids": [..] }` envelope for the
/// `Feedback` arm. Only the lean `text` + `created_at` reach the agent; the
/// `_commit_ids` are internal — the companion echoes them back in a
/// `CommitFeedback` once it delivers the result, and `render_feedback_result`
/// strips them from the agent-facing output. `count == 0` is "no new feedback".
fn feedback_response(items: &[PendingFeedback]) -> std::io::Result<BrokerResponse> {
    let notes: Vec<Value> = items
        .iter()
        .map(|p| serde_json::json!({ "text": p.text, "created_at": p.created_at }))
        .collect();
    let ids: Vec<&str> = items.iter().map(|p| p.id.as_str()).collect();
    Ok(BrokerResponse {
        outcome: serde_json::json!({
            "count": notes.len(),
            "feedback": notes,
            "_commit_ids": ids,
        }),
    })
}

/// Serialize a resolved [`QuestionOutcome`] into a [`BrokerResponse`] for the
/// `Ask` arm. `status` is additive so older companions can continue reading
/// `answers` and `declined`; `fallback` is only present for timeout recovery.
fn ask_response(
    outcome: &QuestionOutcome,
    status: &str,
    fallback: Option<&str>,
) -> std::io::Result<BrokerResponse> {
    let mut value = serde_json::to_value(outcome).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, format!("encode: {e}"))
    })?;
    let object = value.as_object_mut().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "question outcome must serialize as an object",
        )
    })?;
    object.insert("status".into(), Value::String(status.into()));
    if let Some(fallback) = fallback {
        object.insert("fallback".into(), Value::String(fallback.into()));
    }
    Ok(BrokerResponse { outcome: value })
}

/// Serialize a resolved [`SessionInfo`] into a [`BrokerResponse`] for the
/// `SessionInfo` arm — the companion renders it into the `get_session_info`
/// tool result.
fn session_response(info: SessionInfo) -> std::io::Result<BrokerResponse> {
    Ok(BrokerResponse {
        outcome: serde_json::to_value(&info).map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, format!("encode: {e}"))
        })?,
    })
}

fn session_history_response(
    search: crate::acp::session_info::SessionHistorySearch,
) -> std::io::Result<BrokerResponse> {
    Ok(BrokerResponse {
        outcome: serde_json::to_value(search).map_err(|error| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, format!("encode: {error}"))
        })?,
    })
}

fn memory_append_response(
    result: Result<UserMemoryAppendResult, String>,
) -> std::io::Result<BrokerResponse> {
    let outcome = match result {
        Ok(result) => serde_json::to_value(result).map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, format!("encode: {e}"))
        })?,
        Err(message) => memory_failure_outcome("memory_append_failed", message),
    };
    Ok(BrokerResponse { outcome })
}

fn memory_proposal_response(
    result: Result<BrokerMemoryProposalResult, String>,
) -> std::io::Result<BrokerResponse> {
    let outcome = match result {
        Ok(result) => serde_json::to_value(result).map_err(|error| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, format!("encode: {error}"))
        })?,
        Err(message) => memory_failure_outcome("memory_proposal_failed", message),
    };
    Ok(BrokerResponse { outcome })
}

fn memory_recall_response(
    result: Result<crate::user_memory::UserMemoryRecallResult, String>,
) -> std::io::Result<BrokerResponse> {
    let outcome = match result {
        Ok(result) => serde_json::to_value(result).map_err(|error| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, format!("encode: {error}"))
        })?,
        Err(message) => memory_failure_outcome("memory_recall_failed", message),
    };
    Ok(BrokerResponse { outcome })
}

fn memory_documents_read_response(
    result: Result<crate::user_memory::UserMemoryDocumentsReadResult, String>,
) -> std::io::Result<BrokerResponse> {
    let outcome = match result {
        Ok(result) => serde_json::to_value(result).map_err(|error| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, format!("encode: {error}"))
        })?,
        Err(message) => memory_failure_outcome("memory_documents_read_failed", message),
    };
    Ok(BrokerResponse { outcome })
}

fn memory_admin_response(result: Result<Value, String>) -> std::io::Result<BrokerResponse> {
    let outcome = match result {
        Ok(value) => value,
        Err(message) => memory_failure_outcome("memory_admin_failed", message),
    };
    Ok(BrokerResponse { outcome })
}

fn require_memory_login(epoch: u64) -> Result<(), String> {
    if epoch == crate::user_memory::login_epoch() {
        Ok(())
    } else {
        Err("Account changed. Start a new session to use memory.".into())
    }
}

fn require_memory_policy(entry: &TokenEntry) -> Result<(), String> {
    require_memory_login(entry.memory_login_epoch)?;
    let nonce = entry.memory_turn_tracker.active_nonce().ok_or_else(|| {
        format!(
            "Memory policy preflight is required for the active turn ({})",
            crate::user_memory::MEMORY_POLICY_REVISION
        )
    })?;
    if entry
        .memory_policy_loaded_nonce
        .load(std::sync::atomic::Ordering::Acquire)
        == nonce
    {
        return Ok(());
    }
    Err(format!(
        "Memory policy preflight is required before memory calls; invoke the read_memory_policy capability (iyw.memory.policy.read.v1) for the active turn. Reading capability schema alone does not load policy; policy reference: {} ({}).",
        crate::user_memory::MEMORY_POLICY_REFERENCE,
        crate::user_memory::MEMORY_POLICY_REVISION,
    ))
}

fn memory_failure_outcome(default_code: &str, message: String) -> Value {
    let unavailable = message.contains("unavailable for this session");
    let policy_required = message.contains("Memory policy preflight");
    serde_json::json!({
        "error": message,
        "code": if policy_required { "memory_policy_required" } else if unavailable { "memory_session_unavailable" } else { default_code },
        "retryable": policy_required,
        "durableChanged": false,
        "fallback": "host_memory_action",
        "memoryPolicyRequired": policy_required,
        "policy": policy_required.then(|| serde_json::json!({
            "revision": crate::user_memory::MEMORY_POLICY_REVISION,
            "digest": crate::user_memory::memory_policy_digest(),
            "reference": crate::user_memory::MEMORY_POLICY_REFERENCE,
            "summary": crate::user_memory::MEMORY_POLICY_SUMMARY,
        })),
    })
}
/// A canceled outcome when the host drops the waiter without a user answer.
fn ask_canceled_response() -> std::io::Result<BrokerResponse> {
    ask_response(
        &QuestionOutcome {
            answers: Vec::new(),
            declined: true,
        },
        "canceled",
        None,
    )
}

/// A timeout outcome is distinct from an explicit user decline so the Agent
/// can make one bounded attempt to ask through the current chat channel.
fn ask_timeout_response() -> std::io::Result<BrokerResponse> {
    ask_response(
        &QuestionOutcome {
            answers: Vec::new(),
            declined: true,
        },
        "timed_out",
        Some("current_channel"),
    )
}

/// A `Canceled` report for a setup-side rejection the LLM can't react to (bad
/// token, parent gone). Mirrors the old `cancel(..)` DelegationOutcome.
fn report_canceled(message: &str) -> DelegationTaskReport {
    DelegationTaskReport {
        task_id: None,
        status: TaskStatus::Canceled,
        child_conversation_id: None,
        agent_type: None,
        text: None,
        error_code: Some("canceled".into()),
        message: Some(message.into()),
        duration_ms: None,
    }
}

/// A `Failed` report carrying a wire-stable `error_code` for a bad argument.
fn report_failed(error_code: &str, message: &str) -> DelegationTaskReport {
    DelegationTaskReport {
        task_id: None,
        status: TaskStatus::Failed,
        child_conversation_id: None,
        agent_type: None,
        text: None,
        error_code: Some(error_code.into()),
        message: Some(message.into()),
        duration_ms: None,
    }
}

/// An `Unknown` report — used when a status/cancel request fails the token
/// check (we don't leak whether the task exists).
fn unknown_report(task_id: &str) -> DelegationTaskReport {
    DelegationTaskReport {
        task_id: Some(task_id.to_string()),
        status: TaskStatus::Unknown,
        child_conversation_id: None,
        agent_type: None,
        text: None,
        error_code: None,
        message: Some("unknown task id".into()),
        duration_ms: None,
    }
}

fn cancel(message: &str) -> DelegationTaskReport {
    report_canceled(message)
}

fn invalid_agent_type(raw: &str) -> DelegationTaskReport {
    if raw.is_empty() {
        report_failed("invalid_agent_type", "missing agent_type")
    } else {
        report_failed("invalid_agent_type", &format!("invalid agent_type: {raw}"))
    }
}

fn parse_agent_type(raw: &str) -> Option<AgentType> {
    let agent_type = serde_json::from_value(serde_json::Value::String(raw.to_string())).ok()?;
    crate::acp::registry::is_executable_identity(agent_type).then_some(agent_type)
}

/// Default socket path for the running process, scoped to PID so multiple
/// iyw-claw instances on the same machine don't collide.
///
/// Unix: a `.sock` file inside `temp_dir`.
/// Windows: a named pipe address `\\.\pipe\iyw-claw-delegation-<pid>`. Windows
/// named pipes live in their own kernel namespace and ignore `temp_dir`; the
/// argument is kept for signature parity across platforms.
#[cfg(unix)]
pub fn default_socket_path(temp_dir: &Path) -> PathBuf {
    temp_dir.join(format!("iyw-claw-delegation-{}.sock", std::process::id()))
}

#[cfg(windows)]
pub fn default_socket_path(_temp_dir: &Path) -> PathBuf {
    PathBuf::from(format!(
        r"\\.\pipe\iyw-claw-delegation-{}",
        std::process::id()
    ))
}
