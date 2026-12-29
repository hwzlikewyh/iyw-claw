use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use crate::acp::session_failure::SessionFailureRecord;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PromptInputBlock {
    Text {
        text: String,
    },
    Image {
        data: String,
        mime_type: String,
        #[serde(default)]
        uri: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        local_path: Option<String>,
    },
    Resource {
        uri: String,
        #[serde(default)]
        mime_type: Option<String>,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        blob: Option<String>,
    },
    ResourceLink {
        uri: String,
        name: String,
        #[serde(default)]
        mime_type: Option<String>,
        #[serde(default)]
        description: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PromptCapabilitiesInfo {
    pub image: bool,
    pub audio: bool,
    pub embedded_context: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub struct AutoContinuationInfo {
    pub source_generation: i64,
    pub attempt: u8,
    pub reason_code: String,
    pub evidence_kind: String,
    pub phase: String,
}

/// Image attached to a tool call on the ACP wire (e.g. codex-acp v0.14+
/// image generation). Re-export of `models::message::ImageData` — the same
/// payload is used by `ContentBlock::Image` / `ContentBlock::ImageGeneration`
/// and by `ToolCallState.images` for snapshot recovery.
pub type ToolCallImageInfo = crate::models::message::ImageData;

/// 所有 ACP 事件统一通过此 envelope 发出。
/// `seq` 用于前端去重锚点（Phase 0 占位 0，Phase 1 起严格递增）。
/// `connection_id` 上提到顶层，配合 `#[serde(flatten)]` 让 JSON 保持平铺：
/// `{ seq, connection_id, type, ...变体字段 }`。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub seq: u64,
    pub connection_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<crate::acp::session_activity::SessionActivitySnapshot>,
    #[serde(flatten)]
    pub payload: AcpEvent,
}

/// Events pushed from Rust backend to frontend via Tauri event system.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AcpEvent {
    /// 原生下一条建议，不写入对话正文或历史。
    PromptSuggestion { session_id: String, text: Option<String> },
    RuntimeTasksChanged {
        revision: u64,
        persistent: bool,
        #[serde(default)]
        activity: super::runtime_tasks::RuntimeTaskActivity,
    },
    BillingReceipt { receipt: crate::acp::runtime_task_receipts::TaskReceipt },
    /// 上游权威回合内容，修复队列丢失导致的文本缺口和工具顺序。
    ContentRecovered {
        content: Vec<crate::acp::session_state::LiveContentBlock>,
    },
    RuntimeObservation {
        observation: crate::acp::runtime_observation::RuntimeObservation,
    },
    /// 本轮请求实际使用的模型，来自 Fusion 的 `x-iyw-model` 响应头。
    /// 选中路由组时请求模型名只是组的入口，客户端只有从这里才知道这一轮真正用的是哪个模型。
    TurnModel {
        model: String,
    },
    /// Agent returned text content (streaming delta)
    ContentDelta {
        text: String,
    },
    /// Agent thinking/reasoning
    Thinking {
        text: String,
    },
    /// Raw SDK message forwarded from Claude ACP extension notification
    ClaudeSdkMessage {
        session_id: String,
        message: serde_json::Value,
    },
    /// Agent initiated a tool call
    ToolCall {
        tool_call_id: String,
        title: String,
        kind: String,
        status: String,
        content: Option<String>,
        raw_input: Option<String>,
        raw_output: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        locations: Option<serde_json::Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        meta: Option<serde_json::Value>,
        /// Images attached to this tool call (e.g. codex image generation).
        /// `None` when the agent didn't supply any.
        #[serde(skip_serializing_if = "Option::is_none")]
        images: Option<Vec<ToolCallImageInfo>>,
    },
    /// Tool call status/content updated
    ToolCallUpdate {
        tool_call_id: String,
        title: Option<String>,
        status: Option<String>,
        content: Option<String>,
        raw_input: Option<String>,
        raw_output: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        raw_output_append: Option<bool>,
        #[serde(skip_serializing_if = "Option::is_none")]
        locations: Option<serde_json::Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        meta: Option<serde_json::Value>,
        /// Replace-on-update semantics: `Some(v)` replaces the prior `images`
        /// vec on `ToolCallState`, `None` preserves it.
        #[serde(skip_serializing_if = "Option::is_none")]
        images: Option<Vec<ToolCallImageInfo>>,
    },
    /// Agent requests permission
    PermissionRequest {
        request_id: String,
        tool_call: serde_json::Value,
        options: Vec<PermissionOptionInfo>,
        /// Number of requests waiting behind the single visible card.
        #[serde(default)]
        queued: u32,
    },
    /// Queue depth changed without replacing the visible permission card.
    PermissionQueueDepth {
        depth: u32,
    },
    /// User responded to (or the connection drained) a previously-pending
    /// permission request. The responder.respond() side of the SACP exchange
    /// is RPC-only, so without this event downstream consumers
    /// (session_state for snapshot recovery) would have to wait until
    /// TurnComplete to learn that the permission is no longer outstanding —
    /// keeping the session pinned on `Waiting` through whatever work the agent
    /// does after the approval (which, for ExitPlanMode, is the entire
    /// implementation phase).
    PermissionResolved {
        request_id: String,
    },
    /// Turn completed
    TurnComplete {
        session_id: String,
        stop_reason: String,
        agent_type: String,
    },
    /// Host-side one-shot continuation state. This is transient UI state and
    /// never represents a user-authored message.
    AutoContinuation {
        source_generation: i64,
        attempt: u8,
        reason_code: String,
        evidence_kind: String,
        phase: String,
    },
    /// Session established with agent-assigned session ID
    SessionStarted {
        session_id: String,
    },
    /// Agent reported a native title for the current session. Persisted by the
    /// lifecycle subscriber once the connection is bound to a conversation.
    SessionTitleUpdated {
        title: String,
    },
    /// Backend has bound this connection to a conversation row. Emitted exactly
    /// once per connection lifetime, on first prompt that creates the row.
    /// Frontend uses this to associate the connection_id with conversation_id
    /// without polling the DB.
    ///
    /// `parent_conversation_id` / `parent_tool_use_id` are set when the row was
    /// created as a delegation child (see `DelegationLink` in
    /// `acp::delegation`); they are `None` for normal top-level conversations.
    ConversationLinked {
        conversation_id: i32,
        folder_id: i32,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        parent_conversation_id: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        parent_tool_use_id: Option<String>,
    },
    /// Backend has transitioned the conversation row's `status` column.
    /// Emitted by `send_prompt_linked` (`InProgress`) and the lifecycle
    /// subscriber on `TurnComplete` (`PendingReview`). The frontend mirrors
    /// the new status onto its sidebar/list state without re-querying the DB.
    /// `completed` / `cancelled` transitions remain frontend-driven and are
    /// NOT emitted via this event.
    ConversationStatusChanged {
        conversation_id: i32,
        status: crate::db::entities::conversation::ConversationStatus,
    },
    /// Session modes are available for this connection
    SessionModes {
        modes: SessionModeStateInfo,
    },
    /// Session configuration options are available/updated for this connection
    SessionConfigOptions {
        config_options: Vec<SessionConfigOptionInfo>,
        model_switch_capability: ModelSwitchCapability,
    },
    /// Initial selector payloads (modes/config options) have been emitted
    SelectorsReady,
    /// Prompt capabilities for this connection
    PromptCapabilities {
        prompt_capabilities: PromptCapabilitiesInfo,
    },
    /// Whether the agent supports session/fork
    ForkSupported {
        supported: bool,
    },
    /// Current session mode changed
    ModeChanged {
        mode_id: String,
    },
    /// Agent reported plan update for current turn
    PlanUpdate {
        entries: Vec<PlanEntryInfo>,
    },
    /// Connection status changed
    StatusChanged {
        status: ConnectionStatus,
    },
    /// Error occurred
    Error {
        message: String,
        agent_type: String,
        /// Stable machine-readable identifier (e.g. "initialize_timeout").
        /// When present, the frontend renders a localized message keyed on
        /// this code; otherwise it falls back to `message`.
        code: Option<String>,
        /// Redacted, bounded diagnostic evidence for errors that can be
        /// investigated in-app. Kept separate from the one-line message.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        details: Option<String>,
        /// Whether this Error signals connection-level death — i.e. the
        /// `run_connection` task is about to emit `Disconnected` and tear
        /// the session down. Non-terminal Errors (turn failure, `SetMode`
        /// failure, `session/load` fallback, empty-prompt rejection)
        /// leave the connection alive and the next prompt will still work.
        ///
        /// Skipped from serialization — the wire-format payload sent to
        /// the frontend (Tauri / WebSocket) is unchanged. This is purely
        /// an in-process signal between `connection.rs` and the lifecycle
        /// worker so the worker can avoid wrongly cancelling the
        /// conversation row or polluting the broker's cancel reason with
        /// a stale, non-terminal error detail. (Stays `false` after any
        /// JSON round-trip; only the original emitter sees `true`.)
        #[serde(skip, default)]
        terminal: bool,
    },
    /// `session/load` failed in a non-recoverable way (e.g. the agent has no
    /// record of this `session_id`). Emitted instead of silently falling back
    /// to `session/new`, so the frontend can surface the failure with reload
    /// / new-conversation actions.
    SessionLoadFailed {
        session_id: String,
        message: String,
        /// Stable machine-readable identifier — currently
        /// `"resource_not_found"` for JSON-RPC -32002.
        code: String,
    },
    /// JetBrains AIR typed session-failure upsert. Consumers retain the
    /// highest revision for each stable id and infer lifecycle resolution.
    SessionFailure {
        record: SessionFailureRecord,
    },
    /// Available slash commands updated
    AvailableCommands {
        commands: Vec<AvailableCommandInfo>,
    },
    /// Session usage/context window updated during conversation
    UsageUpdate {
        used: u64,
        size: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        compaction_at_tokens: Option<u64>,
        #[serde(default, skip_serializing_if = "is_false")]
        compaction_pending: bool,
    },
    /// Claude transcript activity that occurred outside an iyw-claw prompt
    /// turn. The transcript is authoritative for these turns; live ACP deltas
    /// received out of turn are deliberately not used as a second render path.
    /// `uncertain` means the watcher lost a terminal heartbeat and cannot prove
    /// that all launched external tasks have stopped.
    BackgroundActivity {
        session_id: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        turns: Vec<crate::models::message::MessageTurn>,
        outstanding: u32,
        #[serde(default, skip_serializing_if = "is_false")]
        uncertain: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        settled: Vec<BackgroundSettledInfo>,
        watermark: u64,
    },
    /// A `delegate_to_agent` MCP tool call from the parent agent has spawned a
    /// child sub-session and the child's prompt is in flight. Emitted as soon
    /// as the broker registers the pending call. The frontend uses this to
    /// build the parent ↔ child mapping for inline rendering.
    DelegationStarted {
        parent_connection_id: String,
        parent_tool_use_id: String,
        child_connection_id: String,
        child_conversation_id: i32,
        agent_type: crate::models::agent::AgentType,
    },
    /// The child sub-session has finished (or errored / timed out / been
    /// canceled). The MCP tool_result has been delivered to the parent agent.
    DelegationCompleted {
        parent_connection_id: String,
        parent_tool_use_id: String,
        child_connection_id: String,
        child_conversation_id: i32,
        /// Child agent type. Carried so a frontend that missed the
        /// `DelegationStarted` event (context mounted mid-flight, reconnect,
        /// or web/server snapshot replay that only re-delivered the completion)
        /// can synthesize the binding with the correct agent instead of a
        /// hardcoded default. Mirrors `DelegationStarted.agent_type`.
        agent_type: crate::models::agent::AgentType,
        result: DelegationResultSummary,
    },
    /// A human submitted a prompt from the iyw-claw conversation UI (desktop or
    /// web). Synthetic, notification-only event: it mutates no `SessionState`
    /// field and exists purely to drive the chat-channel "user message" push.
    /// Emitted by `send_prompt_linked` on the genuine UI path only
    /// (`delegation.is_none()`), after the prompt reached the agent, and only
    /// when the message carried text. `text_preview` is already bounded by the
    /// emitter so a large paste can't bloat the event payload / ring buffer /
    /// webhook body.
    UserPromptSent {
        text_preview: String,
    },
    /// The user's submitted prompt, broadcast on the connection stream so OTHER
    /// clients viewing this conversation can synthesize the user turn in real
    /// time. The sending client adds its own optimistic turn and ignores this
    /// echo (it dedups against having an in-flight optimistic turn). Also
    /// captured into `SessionState.pending_user_message` so a client attaching
    /// mid-turn receives it in the snapshot. Emitted only for root sends
    /// (delegation children synthesize their kickoff text separately).
    UserMessage {
        message_id: String,
        blocks: Vec<UserMessageBlock>,
    },
    /// Durable host-owned input waiting for, or acknowledged by, the active
    /// Agent. A single replace-by-id event covers every lifecycle transition so
    /// reconnect replay and multi-window viewers converge without applying
    /// separate partial patches in different orders.
    AgentInputChanged {
        item: crate::acp::AgentInputItem,
    },
    /// The user submitted a live-feedback note while the agent is mid-turn (the
    /// `check_user_feedback` MCP-tool steering path). Broadcast so every client
    /// viewing this conversation renders the pending note, and captured into
    /// `SessionState.feedback` so a mid-turn snapshot attach recovers it.
    /// Idempotent by `item.id` on apply (replay-safe).
    FeedbackSubmitted {
        item: crate::acp::feedback::FeedbackItem,
    },
    /// The agent read one or more pending feedback notes via
    /// `check_user_feedback`. Carries only the note ids + the delivery instant;
    /// clients already hold the note text (from `FeedbackSubmitted` / snapshot)
    /// and just flip those ids to `Delivered`. Idempotent on apply.
    FeedbackConsumed {
        ids: Vec<String>,
        delivered_at: chrono::DateTime<chrono::Utc>,
    },
    /// Pending cooperative feedback was withdrawn before the Agent read it so
    /// the same durable input can enter a safe-force batch instead.
    FeedbackWithdrawn {
        ids: Vec<String>,
    },
    /// An agent called the `ask_user_question` MCP tool: one or more
    /// multiple-choice questions the user must answer before the (blocked) tool
    /// call returns. Broadcast so every client viewing this conversation renders
    /// the interactive card above the input box, and captured into
    /// `SessionState.pending_question` so a client attaching mid-turn (cold
    /// attach, reconnect, another window) recovers it from the snapshot. The
    /// backend parks a one-shot per `question_id` waiting for the answer.
    QuestionRequest {
        question_id: String,
        questions: Vec<crate::acp::question::QuestionSpec>,
    },
    /// A previously-pending question was answered (from any client) or canceled
    /// (the tool call was aborted / the connection drained). Carries only the
    /// `question_id`; clients clear the matching card. Idempotent on apply.
    QuestionResolved {
        question_id: String,
    },
    InteractiveHtmlPresented {
        interaction: crate::acp::interactive_html::InteractiveHtmlState,
    },
    InteractiveHtmlClosed {
        interaction_id: String,
    },
    ChannelConfirmationRequested {
        confirmation: crate::acp::channel_tools::confirmation::PendingChannelConfirmationState,
    },
    ChannelConfirmationResolved {
        confirmation_id: String,
    },
    /// The agent's effective settings (env vars / model provider / native config
    /// files) changed AFTER this connection was spawned, so the running process
    /// is still using its launch-time config. Emitted by
    /// `ConnectionManager::refresh_connection_staleness` when a settings save
    /// drifts a running session's freshly-recomputed config fingerprint away
    /// from its spawn-time snapshot. `stale = false` means a prior drift was
    /// reverted (the user changed the setting back) and the frontend should
    /// clear its "restart to apply" banner. Carried into `SessionState` so a
    /// snapshot attach (web reconnect, window refresh, new tile) recovers the
    /// staleness the one-shot event won't replay for it.
    SessionConfigStale {
        stale: bool,
        kind: ConfigStaleKind,
    },
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// One background task settlement surfaced from the Claude transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundSettledInfo {
    pub task_id: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default)]
    pub wire_visible: bool,
}

/// Which settings surface drifted, so the frontend can word the
/// "restart to apply" banner precisely ("agent config" vs "model provider").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigStaleKind {
    /// Agent env vars / enabled / model-provider binding / native config file.
    AgentConfig,
    /// A model provider row this agent is bound to (url / key / model) changed.
    ModelProvider,
}

/// A block of the user's submitted prompt, broadcast via [`AcpEvent::UserMessage`]
/// and stored in the live snapshot. Intentionally narrower than
/// [`PromptInputBlock`]: only what a viewer needs to render the user turn.
/// `Resource` / `ResourceLink` prompt blocks are folded into `Text` markdown
/// links by [`user_blocks_from_prompt`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum UserMessageBlock {
    Text {
        text: String,
    },
    Image {
        data: String,
        mime_type: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        uri: Option<String>,
    },
}

/// Project the wire `PromptInputBlock`s the sender submitted into the lean
/// [`UserMessageBlock`]s broadcast to viewers: text and images pass through;
/// resources/resource-links collapse to a `[label](uri)` markdown line so a
/// viewer still sees what was attached without shipping blob bytes twice.
pub fn user_blocks_from_prompt(blocks: &[PromptInputBlock]) -> Vec<UserMessageBlock> {
    blocks
        .iter()
        .map(|b| match b {
            PromptInputBlock::Text { text } => UserMessageBlock::Text { text: text.clone() },
            PromptInputBlock::Image {
                data,
                mime_type,
                uri,
                ..
            } => UserMessageBlock::Image {
                data: data.clone(),
                mime_type: mime_type.clone(),
                uri: uri.clone(),
            },
            PromptInputBlock::Resource { uri, .. } => UserMessageBlock::Text {
                text: format!("[{uri}]({uri})"),
            },
            PromptInputBlock::ResourceLink { uri, name, .. } => UserMessageBlock::Text {
                text: format!("[{name}]({uri})"),
            },
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DelegationResultSummary {
    Ok {
        duration_ms: u64,
        /// Bounded preview (≤ ~2 KiB) of the child's final assistant text, so
        /// the parent UI can render the result inline on the live
        /// `delegation_completed` event without re-fetching the child session,
        /// and the chat-channel relay can echo it. `None` for older payloads /
        /// when the child produced no text.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text_preview: Option<String>,
    },
    Err {
        error_code: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionOptionInfo {
    pub option_id: String,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionModeInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionModeStateInfo {
    pub current_mode_id: String,
    pub available_modes: Vec<SessionModeInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionConfigSelectOptionInfo {
    pub value: String,
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionConfigSelectGroupInfo {
    pub group: String,
    pub name: String,
    pub options: Vec<SessionConfigSelectOptionInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionConfigSelectInfo {
    pub current_value: String,
    pub options: Vec<SessionConfigSelectOptionInfo>,
    pub groups: Vec<SessionConfigSelectGroupInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SessionConfigKindInfo {
    Select(SessionConfigSelectInfo),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionConfigOptionInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub kind: SessionConfigKindInfo,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModelSwitchCapability {
    #[default]
    None,
    StartupOnly,
    Interactive,
}

impl ModelSwitchCapability {
    pub fn classify(
        agent_type: crate::models::agent::AgentType,
        options: &[SessionConfigOptionInfo],
    ) -> Self {
        let interactive = options.iter().any(|option| {
            (option.id == "model" || option.category.as_deref() == Some("model"))
                && match &option.kind {
                    SessionConfigKindInfo::Select(select) => !select.options.is_empty(),
                }
        });
        if interactive {
            return Self::Interactive;
        }
        if crate::acp::provider_overlay::uses_managed_gateway(agent_type)
            && !crate::acp::model_catalog::has_authoritative_empty_catalog(agent_type)
        {
            return Self::StartupOnly;
        }
        Self::None
    }
}

/// Read-only snapshot of the modes + config_options an agent advertises
/// when it opens a new session. Used by `ConnectionManager::probe_agent_options`
/// to give the delegation settings UI an authoritative view of what an
/// agent will accept (no reliance on chat-side caches).
///
/// Both fields mirror `SessionState`: `modes` is `None` when the agent
/// reports no mode catalog (e.g. some thin wrappers); `config_options` is
/// empty when the agent advertises no configurable options.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentOptionsSnapshot {
    pub modes: Option<SessionModeStateInfo>,
    pub config_options: Vec<SessionConfigOptionInfo>,
    /// Slash commands the agent advertised during the probe's session, captured
    /// from the same transient connection used for modes/config so callers (e.g.
    /// the automation editor's `/` menu) get them without a live session. Empty
    /// when the agent publishes none within the probe's ready+grace window.
    /// `#[serde(default)]` keeps older snapshots deserializable.
    #[serde(default)]
    pub available_commands: Vec<AvailableCommandInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanEntryInfo {
    pub content: String,
    pub priority: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatus {
    Connecting,
    Connected,
    Prompting,
    Disconnected,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ReplacementReason {
    Replaced,
    AlreadyAbsent,
    PromptBusy,
    ActiveOperation,
    StateUnavailable,
}

impl ReplacementReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Replaced => "replaced",
            Self::AlreadyAbsent => "already_absent",
            Self::PromptBusy => "prompt_busy",
            Self::ActiveOperation => "active_operation",
            Self::StateUnavailable => "state_unavailable",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReplacementResult {
    pub replaced: bool,
    pub reason: ReplacementReason,
}

impl ReplacementResult {
    pub const fn new(replaced: bool, reason: ReplacementReason) -> Self {
        Self { replaced, reason }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ConnectionInfo {
    pub id: String,
    pub agent_type: crate::models::agent::AgentType,
    pub status: ConnectionStatus,
}

/// The live connection currently bound to a conversation, returned by
/// `acp_find_connection_for_conversation`. The endpoint returns `None` when no
/// live connection owns the conversation (the client reads the persisted detail
/// instead of attaching). `event_seq` is the connection's progress at discovery
/// time — informational only; the viewer always does a COLD snapshot attach
/// (no cursor), since it has applied no prior events.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationConnectionInfo {
    pub connection_id: String,
    pub event_seq: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AcpAgentInfo {
    pub agent_type: crate::models::agent::AgentType,
    pub registry_id: String,
    pub registry_version: Option<String>,
    pub name: String,
    pub description: String,
    pub available: bool,
    pub distribution_type: String,
    pub enabled: bool,
    pub sort_order: i32,
    pub installed_version: Option<String>,
    pub env: BTreeMap<String, String>,
    pub config_json: Option<String>,
    pub config_file_path: Option<String>,
    pub opencode_auth_json: Option<String>,
    pub codex_auth_json: Option<String>,
    pub codex_config_toml: Option<String>,
    pub cline_secrets_json: Option<String>,
    /// Raw `~/.hermes/config.yaml` text, attached for the Hermes settings panel's
    /// advanced editor. Only populated for `AgentType::Hermes`.
    pub hermes_config_yaml: Option<String>,
    pub model_provider_id: Option<i32>,
}

/// Lightweight status info for a single agent, used by connect() pre-check.
#[derive(Debug, Clone, Serialize)]
pub struct AcpAgentStatus {
    pub agent_type: crate::models::agent::AgentType,
    pub available: bool,
    pub enabled: bool,
    pub installed_version: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentSkillScope {
    Global,
    Project,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentSkillLayout {
    MarkdownFile,
    SkillDirectory,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentSkillSyncMode {
    #[default]
    Symlink,
    Copy,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentSkillLocation {
    pub scope: AgentSkillScope,
    pub path: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentSkillItem {
    pub id: String,
    pub name: String,
    pub scope: AgentSkillScope,
    pub layout: AgentSkillLayout,
    pub path: String,
    /// Best-effort `description:` extracted from the SKILL.md YAML
    /// frontmatter. `None` when there is no frontmatter or no key.
    pub description: Option<String>,
    /// Structured routing metadata parsed from SKILL.md. Agents use this
    /// compact card for discovery, then read the full Skill before execution.
    pub routing: Option<crate::acp::skill_routing::SkillRoutingCard>,
    pub routing_status: crate::acp::skill_routing::SkillRoutingStatus,
    pub routing_error: Option<String>,
    /// False when iyw-claw has moved the skill into the per-directory disabled
    /// store so agents no longer discover it automatically.
    pub enabled: bool,
    /// True when the skill is published to an agent by copying instead of a
    /// link/junction. Updates to the central source require re-publishing.
    pub copy_mode: bool,
    /// True for skills bundled by the agent CLI itself (e.g. Codex's
    /// `~/.codex/skills/.system/*`). Runtime consumers can still discover
    /// them, while management UIs can hide them; writes are always refused.
    pub read_only: bool,
    /// True when the skill was installed from the iyw-claw official skill
    /// market (recorded via a marker file in the central source directory).
    /// Content is market-managed, so edits are refused, while enable/disable
    /// and uninstall stay available. Unlike `read_only`, management UIs still
    /// list these skills.
    pub official: bool,
    /// True when a market marker owns the central Skill directory.
    pub market_managed: bool,
    pub market_skill_id: Option<String>,
    pub installed_version: Option<String>,
    pub market_visibility: Option<String>,
    pub publisher_type: Option<String>,
    pub market_content_sha256: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSkillFile {
    pub path: String,
    pub content_base64: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentSkillsListResult {
    pub supported: bool,
    pub message: Option<String>,
    pub locations: Vec<AgentSkillLocation>,
    pub skills: Vec<AgentSkillItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgentSkillContent {
    pub skill: AgentSkillItem,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvailableCommandInfo {
    pub name: String,
    pub description: String,
    pub input_hint: Option<String>,
}

/// Internal reply shape from the connection loop back to `manager.fork_session`
/// — protocol-only, before any DB writes. The manager combines this with the
/// freshly-created sibling row id to produce the wire-level `ForkResultInfo`.
#[derive(Debug, Clone)]
pub struct ForkProtocolResult {
    pub forked_session_id: String,
    pub original_session_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForkResultInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edit_send_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edit_send_blocks: Option<Vec<PromptInputBlock>>,
    pub forked_session_id: String,
    pub original_session_id: String,
    /// 仅显式分叉时返回保存源历史的会话行 ID。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sibling_conversation_id: Option<i32>,
}
