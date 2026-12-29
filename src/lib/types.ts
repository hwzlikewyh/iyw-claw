import type { IywAccountSessionDetails } from "./iyw-account-flow"

/** Agent identities with dedicated client-side integration. */
export type BuiltinAgentType =
  | "claude_code"
  | "codex"
  | "open_code"
  | "gemini"
  | "open_claw"
  | "cline"
  | "hermes"
  | "code_buddy"
  | "kimi_code"
  | "pi"
  | "grok"
  | "cursor"
  | "deepseek"

export type CustomAgentType = `custom:${string}`
export type AgentType = BuiltinAgentType | CustomAgentType

export type ReplacementReason =
  | "replaced"
  | "already_absent"
  | "prompt_busy"
  | "active_operation"
  | "state_unavailable"

export interface ReplacementResult {
  replaced: boolean
  reason: ReplacementReason
}

export const CUSTOM_AGENT_PREFIX = "custom:"

const BUILTIN_AGENT_TYPE_SET: ReadonlySet<string> = new Set([
  "claude_code",
  "codex",
  "open_code",
  "gemini",
  "open_claw",
  "cline",
  "hermes",
  "code_buddy",
  "kimi_code",
  "pi",
  "grok",
  "cursor",
  "deepseek",
])

const CUSTOM_AGENT_ID_COLLISIONS: ReadonlySet<string> = new Set([
  ...BUILTIN_AGENT_TYPE_SET,
  "claude-acp",
  "codex-acp",
  "opencode",
  "openclaw-acp",
  "codebuddy-code",
  "kimi-code",
  "pi-acp",
  "grok-build",
  "deepseek-acp",
])

const CUSTOM_AGENT_ID_PATTERN = /^(?!\.)[A-Za-z0-9_.-]{1,64}$/

export function isCustomAgentType(value: unknown): value is CustomAgentType {
  if (typeof value !== "string" || !value.startsWith(CUSTOM_AGENT_PREFIX)) {
    return false
  }
  const registryId = value.slice(CUSTOM_AGENT_PREFIX.length)
  return (
    CUSTOM_AGENT_ID_PATTERN.test(registryId) &&
    !CUSTOM_AGENT_ID_COLLISIONS.has(registryId)
  )
}

export function customAgentId(value: unknown): string | null {
  return isCustomAgentType(value)
    ? value.slice(CUSTOM_AGENT_PREFIX.length)
    : null
}

export function isBuiltinAgentType(value: unknown): value is BuiltinAgentType {
  return typeof value === "string" && BUILTIN_AGENT_TYPE_SET.has(value)
}

export function isAgentType(value: unknown): value is AgentType {
  return isBuiltinAgentType(value) || isCustomAgentType(value)
}

export type AppErrorCode =
  | "invalid_input"
  | "configuration_missing"
  | "configuration_invalid"
  | "not_found"
  | "not_a_git_repository"
  | "already_exists"
  | "permission_denied"
  | "dependency_missing"
  | "network_error"
  | "authentication_failed"
  | "database_error"
  | "io_error"
  | "external_command_failed"
  | "window_operation_failed"
  | "task_execution_failed"
  | (string & {})

export interface AppCommandError {
  code: AppErrorCode
  message: string
  detail?: string | null
  /** Optional dotted i18n key used to render a localized message. */
  i18n_key?: string | null
  /** Optional named parameters substituted into the localized template. */
  i18n_params?: Record<string, string> | null
}

export interface SessionFailureRecord {
  id: string
  revision: number
  category: string
  severity: string
  title: string
  details?: string | null
  actions?: string[]
  resolved: boolean
  /** Client-local dismissal state; the AIR payload does not persist it. */
  dismissed?: boolean
}

export interface AgentProfileStatus {
  agentType: AgentType
  path: string
  overridden: boolean
}

export interface AgentStorageStatus {
  initialized: boolean
  activeRoot: string | null
  suggestedRoot: string | null
  allowSystemDrive: boolean
  restartRequired: boolean
  profilePaths: AgentProfileStatus[]
  previousRoot: string | null
}

export interface AgentStorageRootValidation {
  absolutePath: string
  writable: boolean
  onSystemDrive: boolean
  error: string | null
}

export interface RemoteWorkspaceConnection {
  id: number
  name: string
  base_url: string
  token: string
  sort_order: number
  created_at: string
  updated_at: string
}

export interface RemoteWorkspaceConnectionInput {
  name: string
  baseUrl: string
  token: string
}

export interface ConversationSummary {
  id: string
  agent_type: AgentType
  folder_path: string | null
  folder_name: string | null
  title: string | null
  started_at: string
  ended_at: string | null
  message_count: number
  model: string | null
  git_branch: string | null
}

export type MessageRole = "user" | "assistant" | "system" | "tool"

export interface AgentToolCall {
  tool_name: string
  input_preview?: string | null
  output_preview?: string | null
  is_error: boolean
}

export interface AgentExecutionStats {
  agent_type?: string | null
  status?: string | null
  total_duration_ms?: number | null
  total_tokens?: number | null
  total_tool_use_count?: number | null
  read_count?: number | null
  search_count?: number | null
  bash_count?: number | null
  edit_file_count?: number | null
  lines_added?: number | null
  lines_removed?: number | null
  other_tool_count?: number | null
  tool_calls?: AgentToolCall[]
}

/**
 * Image payload shared across `ContentBlock::Image` /
 * `ContentBlock::ImageGeneration` / ACP wire `ToolCallImageInfo`. Mirror of
 * Rust `models::message::ImageData`.
 */
export interface ImageData {
  data: string
  mime_type: string
  uri?: string | null
}

export type ContentBlock =
  | { type: "text"; text: string }
  | {
      type: "image"
      data: string
      mime_type: string
      uri?: string | null
    }
  | {
      /**
       * codex-acp v0.14+ image generation. Distinct from `image` because
       * codex-acp positions image generation as a first-class
       * `ToolCall(title="Image generation")` carrying revised_prompt + image.
       * Rendered with the dedicated `<GeneratedImagesBlock>` component, not
       * mixed with regular tool-call cards.
       *
       * Singular `image` (not array): codex-acp emits exactly one image per
       * `ToolCall`. Multi-image turns produce N separate ToolCalls. `null`
       * during the in-flight placeholder window between
       * `ImageGenerationBegin` and `ImageGenerationEnd`.
       *
       * `status` mirrors the underlying ToolCallStatus during live streaming
       * so the renderer can distinguish in-flight vs. failed when no image
       * arrives. Absent on Rust-emitted blocks (JSONL replay only emits
       * blocks with a present image, so absence is treated as success).
       */
      type: "image_generation"
      revised_prompt?: string | null
      image?: ImageData | null
      status?: ToolCallStatus | null
      /** Live-only source metadata used to preserve delivery registration. */
      tool_name?: string | null
      tool_output?: string | null
    }
  | {
      /** Frontend representation of the built-in MCP `show_image` tool. */
      type: "display_image"
      caption: string | null
      name: string
      source_kind: "file" | "url" | null
      image: ImageData
    }
  | {
      type: "tool_use"
      tool_use_id: string | null
      tool_name: string
      input_preview: string | null
      /**
       * ACP extensibility metadata for this tool call. Opaque pass-through
       * — both the live snapshot (`ToolCallState.meta`) and the persisted
       * message-row variant carry the same shape. Delegation writes
       * `meta["iyw-claw.delegation"] = { status, child_connection_id,
       * child_conversation_id, error_code? }` here.
       */
      meta?: Record<string, unknown> | null
    }
  | {
      type: "tool_result"
      tool_use_id: string | null
      output_preview: string | null
      is_error: boolean
      agent_stats?: AgentExecutionStats | null
      /**
       * Images returned in a tool result (e.g. Claude Code's `Read` of a
       * PNG/JPEG, or a multi-page PDF read returning one image per page).
       * Mirror of Rust `ContentBlock::ToolResult.images`. The adapter renders
       * these in-position as `generated-image` cards so the historical (JSONL
       * replay) path matches the live ACP stream — which surfaces the same
       * bytes via `ToolCallInfo.images` and an `image_generation` block.
       * Absent/empty for the common text-only tool result.
       */
      images?: ImageData[] | null
    }
  | { type: "thinking"; text: string }
  /**
   * Frontend-only, LIVE-stream synthetic block. It is NEVER persisted and
   * NEVER emitted by the Rust JSONL parsers — the persisted plan path is a
   * `TodoWrite` tool_use block. It exists purely so a live plan can survive
   * `buildStreamingTurnsFromLiveMessage` → `adaptContentBlock` without being
   * down-converted into a `thinking`/reasoning block. Mirrors the reducer's
   * `LiveContentBlock` plan variant in `acp-connections-context.tsx` (NOT the
   * `kind`-tagged snapshot type lower in this file). Because it is live-only,
   * persistence/export switches over `ContentBlock` never receive it.
   */
  | { type: "plan"; entries: PlanEntryInfo[] }

export type TurnRole = "user" | "assistant" | "system"

export interface TurnUsage {
  confirmed_points?: ConfirmedConsumption | null
  estimated_points?: number | null
  input_tokens: number
  output_tokens: number
  cache_creation_input_tokens: number
  cache_read_input_tokens: number
}

export interface SessionStats {
  confirmed_consumption?: ConfirmedConsumption | null
  total_usage: TurnUsage | null
  total_tokens?: number | null
  total_duration_ms: number
  context_window_used_tokens?: number | null
  context_window_max_tokens?: number | null
  context_window_usage_percent?: number | null
}

export interface MessageTurn {
  fork_message_id?: string | null
  id: string
  role: TurnRole
  blocks: ContentBlock[]
  timestamp: string
  usage?: TurnUsage | null
  duration_ms?: number | null
  model?: string | null
  /** Wall-clock completion time (ISO). Each Rust parser sets this to its
   * own end-marker (e.g. OpenCode's `time.completed`, or just the event-log
   * `timestamp` for agents that log post-generation). Notably this is NOT
   * `timestamp + duration_ms` — those two fields encode unrelated spans in
   * most parsers. */
  completed_at?: string | null
}

export interface ConversationDetail {
  summary: ConversationSummary
  turns: MessageTurn[]
  session_stats?: SessionStats | null
  transcript_watermark?: number | null
}

export interface FolderInfo {
  path: string
  name: string
  agent_types: AgentType[]
  conversation_count: number
}

export interface AgentConversationCount {
  agent_type: AgentType
  conversation_count: number
}

export interface AgentStats {
  total_conversations: number
  total_messages: number
  by_agent: AgentConversationCount[]
}

export interface SidebarData {
  folders: FolderInfo[]
  stats: AgentStats
}

export interface FolderHistoryEntry {
  id: number
  path: string
  name: string
  last_opened_at: string
}

export interface FolderDetail {
  id: number
  name: string
  path: string
  git_branch: string | null
  default_agent_type: AgentType | null
  last_opened_at: string
  sort_order: number
  color: string
  /**
   * Root folder this one was created under (worktree folders only); null for
   * top-level folders. Flattened — a worktree of a worktree still points at the
   * original root. Drives the sidebar merge and worktree-branch detection.
   */
  parent_id: number | null
  /**
   * Folder classification. `chat` folders back folderless chat-mode
   * conversations: kept in `allFolders` so cwd / active-folder resolve, but
   * hidden from user-facing folder lists; their conversations route to the
   * sidebar "Chat" group and folder-bound chrome is hidden while one is active.
   */
  kind: FolderKind
}

export type BotGroupReplyMode = "selected" | "all" | "mention"

export interface BotCapabilityCeiling {
  hostRead: boolean
  hostWrite: boolean
  terminal: boolean
  mcp: boolean
}

export interface BotProfile {
  id: number
  name: string
  description: string
  agentType: AgentType
  modelId?: string | null
  avatar?: number
  persona: string
  enabled: boolean
  capabilities: BotCapabilityCeiling
}

export interface BotWorkspace {
  folderId: number
  path: string
  branch: string | null
}

export interface BotGroupMember {
  bot: BotProfile
  sortOrder: number
  workspace: BotWorkspace | null
}

export interface BotGroupTopic {
  id: number
  groupId: number
  title: string
  updatedAt: string
}

export interface BotGroup {
  id: number
  conversationId?: number | null
  name: string
  folderId: number
  folderPath: string
  replyMode: BotGroupReplyMode
  selectedBotId: number | null
  members: BotGroupMember[]
  topics: BotGroupTopic[]
}

export interface BotGroupMessage {
  botAvatar?: number | null
  id: number
  topicId: number
  runId: number | null
  runStepId: number | null
  clientMessageId: string | null
  senderKind: "user" | "bot" | "system"
  botId: number | null
  botName: string | null
  content: string
  createdAt: string
}

export interface BotGroupRunStep {
  id: number
  runId: number
  bot: BotProfile
  workspace: BotWorkspace | null
  conversationId: number
  parentStepId: number | null
  handoffDepth: number
  status:
    | "queued"
    | "starting"
    | "running"
    | "waiting"
    | "completed"
    | "failed"
    | "stopped"
  baselineTurnCount: number
  connectionId: string | null
  claimedAt: string | null
  error: string | null
  createdAt: string
  updatedAt: string
  completedAt: string | null
}

export interface BotGroupRun {
  rounds?: number | null
  membersPerRound?: number | null
  id: number
  topicId: number
  rootMessageId: number
  state: "running" | "waiting" | "completed" | "stopped" | "failed"
  createdAt: string
  updatedAt: string
  completedAt: string | null
  failure: string | null
  steps: BotGroupRunStep[]
}

/**
 * Result of `createChatConversation`: the new conversation id plus the hidden
 * chat folder backing it, so the caller can drop the folder straight into
 * `allFolders` (resolving cwd / active-folder) without a refetch.
 */
export interface CreateChatConversationResult {
  conversationId: number
  folderId: number
  folder: FolderDetail
}

/**
 * Result of `createChatDir`: a freshly created chat-mode scratch directory
 * (filesystem only — no DB rows). Used to connect ACP at a real cwd the instant
 * "no-folder mode" is selected; the conversation is still created lazily on the
 * first send, reusing this path.
 */
export interface CreateChatDirResult {
  path: string
}

export interface OpenedTab {
  id: number
  folder_id: number
  conversation_id: number | null
  agent_type: AgentType
  position: number
  is_active: boolean
  is_pinned: boolean
}

export interface DbConversationSummary {
  id: number
  folder_id: number
  title: string | null
  /** True once the user renamed this conversation by hand; the backend then
   *  stops auto-deriving its title from the session file. */
  title_locked: boolean
  title_source: "user_fallback" | "codex_summary" | "agent" | "manual"
  agent_type: AgentType
  status: string
  /** Mirrors `conversation.kind` — drives sidebar visibility and grouping. */
  kind: ConversationKind
  model: string | null
  git_branch: string | null
  external_id: string | null
  message_count: number
  /** Number of direct, non-deleted delegation children (computed by the backend
   *  `fill_child_counts` aggregate). `child_count > 0` means this conversation is
   *  expandable into its sub-session subtree — drives the sidebar chevron. */
  child_count: number
  created_at: string
  updated_at: string
  /** When the user pinned this conversation (ISO string), or null if not pinned.
   *  Drives the sidebar's "Pinned" section (sorted by this descending); a pinned
   *  conversation is shown there instead of in its folder group. */
  pinned_at: string | null
  parent_id?: number | null
  parent_tool_use_id?: string | null
  delegation_call_id?: string | null
}

/** Payload for the global `conversation://changed` side-channel that keeps
 *  every client's sidebar list/status in sync across desktop + browsers.
 *  Mirrors the Rust `ConversationChange` enum (serde `tag = "kind"`). */
export type ConversationChange =
  | { kind: "upsert"; summary: DbConversationSummary }
  | { kind: "deleted"; id: number }
  | { kind: "status"; id: number; status: string }

export const CONVERSATION_CHANGED_EVENT = "conversation://changed"

/** Payload for the global `folder://changed` side-channel. A folder created or
 *  updated headlessly — e.g. the automation engine minting a per-run worktree —
 *  reaches every client's workspace list so a conversation produced inside it can
 *  be grouped/rendered in the sidebar. Mirrors the Rust `FolderChange` enum
 *  (serde `tag = "kind"`). Distinct from `folder://open-in-workspace`, whose
 *  listener also opens + focuses a tab. */
export type FolderChange = { kind: "upsert"; folder: FolderDetail }

export const FOLDER_CHANGED_EVENT = "folder://changed"

/** Global side-channel announcing a live-feedback enable/disable (payload is
 *  `FeedbackSettings`). The settings UI runs in a separate window, so the
 *  conversation feedback bar converges on this backend broadcast rather than a
 *  frontend-only cache. Mirrors the Rust `FEEDBACK_SETTINGS_CHANGED_EVENT`. */
export const FEEDBACK_SETTINGS_CHANGED_EVENT = "feedback-settings://changed"

/** Payload for the global `tabs://changed` side-channel that keeps every
 *  client's open-tab set in sync across desktop + browsers. Mirrors the Rust
 *  `TabsChanged` struct. The full conversation-bound tab set is sent as a
 *  snapshot (idempotent apply); `is_active` marks the focused tab, which is
 *  mirrored across clients. `origin` is echoed so the originator ignores its
 *  own broadcast; the sentinel `"server"` marks cascade changes every client
 *  applies. */
export interface TabsChanged {
  version: number
  origin: string
  tabs: OpenedTab[]
}

export const TABS_CHANGED_EVENT = "tabs://changed"

/** Response of `list_opened_tabs`: the persisted set + current workspace tab
 *  version (clients seed their compare-and-set / echo logic from it). */
export interface OpenedTabsSnapshot {
  items: OpenedTab[]
  version: number
}

/** Response of the `save_opened_tabs` compare-and-set. When `accepted` is false
 *  the save was stale (another client won) and `tabs` is the current truth to
 *  reconcile against. */
export interface SaveTabsOutcome {
  accepted: boolean
  version: number
  tabs: OpenedTab[]
}

export interface ImportResult {
  imported: number
  updated: number
  skipped: number
}

export interface DbConversationDetail {
  backend_consumption?: {
    /** Indexed by native fork_message_id across session segments. */
    turns: Record<string, ConfirmedConsumption>
    session: ConfirmedConsumption
    own?: ConfirmedConsumption | null
    scopes?: Record<string, ConfirmedConsumption>
  } | null
  summary: DbConversationSummary
  turns: MessageTurn[]
  session_stats?: SessionStats | null
  transcript_watermark?: number | null
  history_total_turns: number
  history_start: number
  history_assistant_turns_before?: number
  history_stale: boolean
  /**
   * Id of the persisted user turn the backend identified as the in-flight prompt
   * (present only while a turn is running on this conversation's connection). The
   * timeline uses it to locate — and, while the live reply is in hand, hide — the
   * partial assistant turn some agents (OpenCode, Gemini) persist after the prompt
   * mid-stream, which would otherwise double-render against the live reply.
   */
  in_flight_user_turn_id?: string | null
}

export interface ConfirmedConsumption {
  account_scope?: string | null
  amount: string | null
  state: "confirmed" | "partial" | "pending" | "unavailable"
  compaction_points?: string | null
  usage?: TurnUsage | null
  charged_points?: string | null
  settlement_statuses?: Record<string, number>
  records?: ConsumptionStage[]
}

export interface ConsumptionStage {
  purpose?: string | null
  display_name?: string | null
  request_id: string
  stage_key: string
  actual_points: string | null
  charged_points: string | null
  settlement_status: string
}

export interface ConversationContextPrimer {
  text: string
  includedUserTurns: number
  totalUserTurns: number
  truncated: boolean
}

export type ConversationStatus =
  | "in_progress"
  | "pending_review"
  | "completed"
  | "cancelled"

/** Mirrors Rust `ConversationKind` (src-tauri/src/db/entities/conversation.rs).
 *  `loop` rows belong to the Loop Engineering workbench and never appear in
 *  the sidebar list; `bot_group` rows are private member sessions; `delegate`
 *  rows nest under their parent's tool-call view. */
export type ConversationKind =
  | "regular"
  | "chat"
  | "loop"
  | "bot_group"
  | "delegate"

/** Mirrors Rust `FolderKind` (src-tauri/src/db/entities/folder.rs).
 *  `loop_worktree` is reserved for M2+ — add it here when the variant lands. */
export type FolderKind = "regular" | "chat" | "bot_group"

export const STATUS_ORDER: ConversationStatus[] = [
  "in_progress",
  "pending_review",
  "completed",
  "cancelled",
]

export const STATUS_LABELS: Record<ConversationStatus, string> = {
  in_progress: "In Progress",
  pending_review: "Review",
  completed: "Completed",
  cancelled: "Cancelled",
}

export const STATUS_COLORS: Record<ConversationStatus, string> = {
  in_progress: "bg-yellow-400",
  pending_review: "bg-blue-500",
  completed: "bg-green-500",
  cancelled: "bg-red-500",
}

export const AGENT_DISPLAY_ORDER: BuiltinAgentType[] = [
  "codex",
  "hermes",
  "open_code",
  "open_claw",
  "code_buddy",
  "claude_code",
  "gemini",
  "cline",
  "kimi_code",
  "pi",
  "grok",
  "cursor",
  "deepseek",
]

const AGENT_DISPLAY_ORDER_INDEX = new Map<AgentType, number>(
  AGENT_DISPLAY_ORDER.map((agent, index) => [agent, index] as const)
)

export function compareAgentType(a: AgentType, b: AgentType): number {
  const aIndex = AGENT_DISPLAY_ORDER_INDEX.get(a) ?? Number.MAX_SAFE_INTEGER
  const bIndex = AGENT_DISPLAY_ORDER_INDEX.get(b) ?? Number.MAX_SAFE_INTEGER
  return aIndex - bIndex || a.localeCompare(b)
}

export const ALL_AGENT_TYPES: BuiltinAgentType[] = [
  "codex",
  "hermes",
  "open_code",
  "open_claw",
  "code_buddy",
  "claude_code",
  "gemini",
  "cline",
  "kimi_code",
  "pi",
  "grok",
  "cursor",
  "deepseek",
]

export const MODEL_PROVIDER_AGENT_TYPES: BuiltinAgentType[] = [
  "claude_code",
  "codex",
  "gemini",
]

export const MANAGED_MODEL_OPTIONS = [
  "gpt-5.4",
  "claude-opus-4-6",
  "deepseek-v4-pro",
  "deepseek-v4-flash",
  "doubao-seed-2-1-pro-260628",
  "gemini-3.1-pro-preview",
  "qwen3.7-max",
] as const

export const MANAGED_DEFAULT_MODEL = MANAGED_MODEL_OPTIONS[0]

/**
 * How a Hermes provider's credentials are supplied:
 * - `apiKey`: iyw-claw writes the key to `~/.hermes/.env`.
 * - `oauth`: set through the terminal `--setup` flow (no API-key field).
 * - `aws`: resolved from the AWS SDK credential chain (no API-key field).
 */
export type HermesProviderKind = "apiKey" | "oauth" | "aws"

/**
 * Curated Hermes providers the settings panel edits via structured fields.
 * Mirrors the backend `HERMES_PROVIDERS` table (commands/acp.rs), whose ids and
 * `.env` key vars come from Hermes' own `hermes_cli/auth.py` PROVIDER_REGISTRY.
 * The provider choice drives the linkage between the API key (~/.hermes/.env)
 * and the general config (~/.hermes/config.yaml `model.provider`/`base_url`).
 */
export interface HermesProviderOption {
  /** Canonical `model.provider` id written to config.yaml. */
  id: string
  /** Brand display name shown in the provider dropdown (not localized). */
  label: string
  /** Whether the provider takes a user-supplied base URL (OpenAI-compatible). */
  needsBaseUrl: boolean
  kind: HermesProviderKind
}

export const HERMES_PROVIDERS: HermesProviderOption[] = [
  // API-key providers — iyw-claw writes the key var to ~/.hermes/.env.
  {
    id: "openrouter",
    label: "OpenRouter",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "openai-api",
    label: "OpenAI / Compatible",
    needsBaseUrl: true,
    kind: "apiKey",
  },
  // Hermes' built-in `custom` provider: a user-supplied OpenAI-compatible
  // endpoint. Unlike `openai-api` (key in ~/.hermes/.env), `custom` stores its
  // key + endpoint INLINE in config.yaml (`model.api_key`/`model.base_url`);
  // the backend routes them there. Shows both API Key + API URL fields.
  {
    id: "custom",
    label: "Custom (OpenAI-compatible)",
    needsBaseUrl: true,
    kind: "apiKey",
  },
  {
    id: "anthropic",
    label: "Anthropic",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "gemini",
    label: "Google AI Studio",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "deepseek",
    label: "DeepSeek",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "xai",
    label: "xAI Grok",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "zai",
    label: "Z.AI / GLM",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "minimax",
    label: "MiniMax",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "minimax-cn",
    label: "MiniMax (China)",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "kimi-coding",
    label: "Kimi / Moonshot",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "kimi-coding-cn",
    label: "Kimi / Moonshot (China)",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "nvidia",
    label: "NVIDIA NIM",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "alibaba",
    label: "Qwen (DashScope)",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "alibaba-coding-plan",
    label: "Alibaba Coding Plan",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "copilot",
    label: "GitHub Copilot",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "lmstudio",
    label: "LM Studio",
    needsBaseUrl: true,
    kind: "apiKey",
  },
  {
    id: "azure-foundry",
    label: "Azure Foundry",
    needsBaseUrl: true,
    kind: "apiKey",
  },
  {
    id: "stepfun",
    label: "StepFun",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "arcee",
    label: "Arcee AI",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "gmi",
    label: "GMI Cloud",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "huggingface",
    label: "Hugging Face",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "kilocode",
    label: "Kilo Code",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "opencode-zen",
    label: "OpenCode Zen",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "opencode-go",
    label: "OpenCode Go",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "xiaomi",
    label: "Xiaomi MiMo",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "tencent-tokenhub",
    label: "Tencent TokenHub",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "ollama-cloud",
    label: "Ollama Cloud",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  {
    id: "novita",
    label: "Novita AI",
    needsBaseUrl: false,
    kind: "apiKey",
  },
  // OAuth / external providers — credentials set via the terminal `--setup` flow.
  {
    id: "nous",
    label: "Nous Portal",
    needsBaseUrl: false,
    kind: "oauth",
  },
  {
    id: "openai-codex",
    label: "OpenAI Codex",
    needsBaseUrl: false,
    kind: "oauth",
  },
  {
    id: "minimax-oauth",
    label: "MiniMax",
    needsBaseUrl: false,
    kind: "oauth",
  },
  {
    id: "xai-oauth",
    label: "xAI Grok",
    needsBaseUrl: false,
    kind: "oauth",
  },
  {
    id: "qwen-oauth",
    label: "Qwen",
    needsBaseUrl: false,
    kind: "oauth",
  },
  {
    id: "google-gemini-cli",
    label: "Gemini CLI",
    needsBaseUrl: false,
    kind: "oauth",
  },
  {
    id: "copilot-acp",
    label: "GitHub Copilot ACP",
    needsBaseUrl: false,
    kind: "oauth",
  },
  // AWS Bedrock — credentials from the AWS SDK chain.
  {
    id: "bedrock",
    label: "AWS Bedrock",
    needsBaseUrl: false,
    kind: "aws",
  },
]

/**
 * Normalized Hermes config projection returned in `AcpAgentInfo.config_json`
 * for `agent_type === "hermes"` (parsed from ~/.hermes/.env + config.yaml).
 */
export interface HermesLocalConfig {
  provider?: string
  model?: string
  baseUrl?: string
  apiKey?: string
  hermesHome?: string
  setupCommand?: string
  modelCommand?: string
}

export const AGENT_LABELS: Record<BuiltinAgentType, string> = {
  claude_code: "远山",
  codex: "星河",
  open_code: "云舟",
  gemini: "流光",
  open_claw: "开放之爪",
  cline: "逐风",
  hermes: "赫尔墨斯",
  code_buddy: "青岚",
  kimi_code: "月白",
  pi: "墨川",
  grok: "知微",
  cursor: "Cursor",
  deepseek: "DeepSeek Harness",
}

export const AGENT_COLORS: Record<BuiltinAgentType, string> = {
  claude_code: "bg-[#D97757]",
  codex: "bg-[#7A9DFF]",
  open_code: "bg-black",
  gemini: "bg-[#3186FF]",
  open_claw: "bg-emerald-600",
  cline: "bg-purple-500",
  hermes: "bg-amber-500",
  code_buddy: "bg-[#0052D9]",
  kimi_code: "bg-[#1783FF]",
  pi: "bg-[#0D9488]",
  grok: "bg-neutral-900",
  cursor: "bg-zinc-800",
  deepseek: "bg-[#4D6BFE]",
}

// ACP connection status (matches Rust ConnectionStatus)
export type ConnectionStatus =
  | "connecting"
  | "connected"
  | "prompting"
  | "disconnected"
  | "error"

export interface PromptCapabilitiesInfo {
  image: boolean
  audio: boolean
  embedded_context: boolean
}

export type PromptInputBlock =
  | { type: "text"; text: string }
  | {
      type: "image"
      data: string
      mime_type: string
      uri?: string | null
      local_path?: string | null
    }
  | {
      type: "resource"
      uri: string
      mime_type?: string | null
      text?: string | null
      blob?: string | null
    }
  | {
      type: "resource_link"
      uri: string
      name: string
      mime_type?: string | null
      description?: string | null
    }

export type AgentInputStatus =
  | "waiting"
  | "dispatching"
  | "fallback_queued"
  | "consumed"
  | "failed"
  | "deleted"

export type AgentInputStrategy =
  | "native_steer"
  | "cooperative_feedback"
  | "deferred_next"
  | "safe_force_next"

export type InputDelivery = "smart" | "queue" | "interrupt"

export interface AgentInputPayload {
  blocks: PromptInputBlock[]
  display_text: string
  mode_id?: string | null
  delivery?: InputDelivery
}

export interface AgentInputItem {
  id: string
  conversation_id: number
  connection_id: string | null
  target_turn_generation: number | null
  agent_type: AgentType
  payload: AgentInputPayload
  strategy: AgentInputStrategy | null
  status: AgentInputStatus
  dispatch_attempt: number
  last_error: string | null
  sort_index: number
  force_batch_id: string | null
  force_requested_at: string | null
  created_at: string
  dispatched_at: string | null
  consumed_at: string | null
}

export interface PromptDraft {
  blocks: PromptInputBlock[]
  displayText: string
  /** Official scenario package metadata retained through queue/send boundaries. */
  skillPackage?: PromptSkillPackage
}

export interface PromptSkillPackage {
  id: string
  slug: string
  version: string
  hiddenFromDisplay?: boolean
}

// Permission option info from agent
export interface PermissionOptionInfo {
  option_id: string
  name: string
  kind: string
}

// --- ask_user_question (mirror of Rust `crate::acp::question`) ---

/** One selectable choice in an `ask_user_question` (mirror of `QuestionOption`). */
export interface QuestionOption {
  label: string
  description: string
}

/** A single multiple-choice question (mirror of Rust `QuestionSpec`). `id` is
 *  the backend-minted correlation key the answer is submitted against. */
export interface QuestionSpec {
  ui?: import("./question-ui").QuestionUi | null
  input?: QuestionInputSpec
  secret?: boolean
  optional?: boolean
  id: string
  question: string
  header: string
  multi_select: boolean
  options: QuestionOption[]
}

export interface QuestionInputSpec {
  schema: {
    type: "string" | "number" | "integer" | "boolean" | "array"
    minLength?: number
    maxLength?: number
    minimum?: number
    maximum?: number
    minItems?: number
    maxItems?: number
    pattern?: string
    format?: "email" | "uri" | "date" | "date-time"
  }
  values: Record<string, string>
  default_values: string[]
  allow_other: boolean
}

/** Awaiting-answer question set on the session (mirror of `PendingQuestionState`). */
export interface InteractiveHtmlState {
  interaction_id: string
  title: string
  html: string
  url?: string | null
  wait_for_response: boolean
}

export interface PendingQuestionState {
  question_id: string
  questions: QuestionSpec[]
  created_at: string
}

export interface PendingChannelConfirmationState {
  confirmation_id: string
  action: "delete_channel" | "delete_credential"
  channel_id: number
  channel_name: string
  channel_type: string
  enabled: boolean
  local_record_count: number
  created_at: string
  expires_at: string
}

/** One question's answer submitted to `acp_answer_question`. `labels` carries
 *  the selected option labels plus any free-text "Other" the user typed. */
export interface QuestionAnswerItem {
  questionId: string
  labels: string[]
}

/** The full submission to `acp_answer_question`. `declined` is set when the
 *  user dismissed the card without choosing. */
export interface QuestionAnswer {
  answers: QuestionAnswerItem[]
  declined: boolean
}

export interface SessionModeInfo {
  id: string
  name: string
  description?: string | null
}

export interface SessionModeStateInfo {
  current_mode_id: string
  available_modes: SessionModeInfo[]
}

export interface SessionConfigSelectOptionInfo {
  value: string
  name: string
  displayGroup?: string
  description?: string | null
  iconUrl?: string | null
  priceMultiplier?: number | null
  /** Model-only metadata used by the model picker to preview per-model
   * reasoning and response-mode capabilities before selecting the model. */
  modelBehavior?: {
    reasoningOptions: SessionConfigSelectOptionInfo[]
    defaultReasoningEffort: string | null
    savedReasoningEffort?: string | null
    fastModeSupported: boolean
    fastModeDefaultEnabled: boolean
  }
}

export interface SessionConfigSelectGroupInfo {
  group: string
  name: string
  options: SessionConfigSelectOptionInfo[]
}

export interface SessionConfigSelectInfo {
  current_value: string
  options: SessionConfigSelectOptionInfo[]
  groups: SessionConfigSelectGroupInfo[]
}

export type SessionConfigKindInfo = { type: "select" } & SessionConfigSelectInfo

export interface SessionConfigOptionInfo {
  id: string
  name: string
  description?: string | null
  category?: string | null
  kind: SessionConfigKindInfo
}

export interface AgentOptionsSnapshot {
  modes: SessionModeStateInfo | null
  config_options: SessionConfigOptionInfo[]
  /** Slash commands captured during the same transient probe as modes/config
   *  (empty when the agent advertises none in the probe window). */
  available_commands: AvailableCommandInfo[]
}

export interface AgentDelegationDefaults {
  mode_id?: string | null
  config_values: Record<string, string>
}

// ─── Automations ───────────────────────────────────────────────────────────
// Mirrors src-tauri/src/models/automation.rs. Wire form is snake_case (serde
// default), matching AgentDelegationDefaults.

export type AutomationTriggerKind = "schedule" | "manual"
export type AutomationIsolation = "worktree_per_run" | "shared_in_root"
export type AutomationRunStatus =
  | "running"
  | "succeeded"
  | "failed"
  | "cancelled"
  | "skipped"

/** Display-only cache so the editor can render a value the live agent no longer
 *  offers (marked unavailable) instead of silently dropping it. */
export interface AutomationLabelSnapshot {
  bot_avatar?: number
  agent_label?: string
  mode_label?: string
  config_labels?: Record<string, string>
  folder_label?: string
  branch_label?: string
}

/** The captured composer snapshot stored in `automation.config`. `mode_id` +
 *  `config_values` are exactly AgentDelegationDefaults; the model rides inside
 *  `config_values["model"]`, never as its own field. */
export interface AutomationConfig {
  bot_target?: { groupId: number; topicId: number; botId: number }
  notification_channel_id?: number | null
  prompt_blocks: PromptInputBlock[]
  display_text: string
  mode_id?: string | null
  config_values: Record<string, string>
  label_snapshot?: AutomationLabelSnapshot | null
}

export interface Automation {
  id: number
  name: string
  enabled: boolean
  trigger_kind: AutomationTriggerKind
  cron: string | null
  timezone: string
  next_run_at: string | null
  agent_type: AgentType
  root_folder_id: number | null
  isolation: AutomationIsolation
  branch: string | null
  is_remote_branch: boolean
  // Serialized from an opaque JSON column; the backend falls back to `null`
  // when a stored blob fails to parse, so readers must guard against it.
  config: AutomationConfig | null
  last_run_at: string | null
  last_run_status: string | null
  last_run_conversation_id: number | null
  unseen_failures: number
  created_at: string
  updated_at: string
}

export interface AutomationRun {
  bot_target?: AutomationConfig["bot_target"] | null
  retry_of_run_id: number | null
  retry_run_id: number | null
  notification_channel_id: number | null
  notification_channel_name: string | null
  notification_status: string | null
  notification_error: string | null
  id: number
  automation_id: number
  status: AutomationRunStatus
  trigger: string
  scheduled_for: string | null
  started_at: string | null
  ended_at: string | null
  conversation_id: number | null
  worktree_folder_id: number | null
  stop_reason: string | null
  error: string | null
  summary: string | null
  created_at: string
}

/** Full create/update payload — the editor saves the whole automation wholesale. */
export interface AutomationDraft {
  name: string
  enabled: boolean
  trigger_kind: AutomationTriggerKind
  cron: string | null
  timezone: string
  agent_type: AgentType
  root_folder_id: number | null
  isolation: AutomationIsolation
  branch: string | null
  is_remote_branch: boolean
  config: AutomationConfig
}

export interface AutomationDraftSource {
  name: string
  agentType: AgentType
  rootFolderId: number
  prompt: string
}

export interface AutomationTemplateInfo {
  id: string
  template_key: string
  title_key: string
  description_key: string
  prompt: string
  trigger_kind: AutomationTriggerKind
  cron: string
}

export interface PlanEntryInfo {
  content: string
  priority: string
  status: string
}

export interface AutoContinuationInfo {
  source_generation: number
  attempt: number
  reason_code: string
  evidence_kind: string
  phase: "started" | "in_flight" | "needs_user_action" | "completed"
}

export interface AvailableCommandInfo {
  name: string
  description: string
  input_hint?: string | null
}

export interface SessionUsageUpdateInfo {
  used: number
  size: number
  compaction_at_tokens?: number | null
  compaction_pending?: boolean
}

export interface BackgroundSettledInfo {
  task_id: string
  status: string
  summary?: string | null
  tool_use_id?: string | null
  result?: string | null
  wire_visible?: boolean
}

/**
 * Wire-level image attached to a tool call (e.g. codex image generation).
 * Mirrors Rust's `ToolCallImageInfo`. Reused by snapshot endpoints and
 * live `tool_call(_update)` events.
 */
export interface ToolCallImageWire {
  data: string
  mime_type: string
  uri?: string | null
}

// ACP events pushed from Rust backend (discriminated by "type" field)
export type AcpEvent =
  | { type: "prompt_suggestion"; session_id: string; text: string | null }
  | {
      type: "runtime_tasks_changed"
      revision: number
      persistent: boolean
      activity?: import("./runtime-tasks").RuntimeTaskActivity
    }
  | { type: "billing_receipt"; receipt: unknown }
  | { type: "content_recovered"; content: LiveContentBlock[] }
  | { type: "runtime_observation"; observation: unknown }
  /** 本轮请求实际使用的模型，由本地网关从 Fusion 的 `x-iyw-model` 响应头回传。 */
  | { type: "turn_model"; model: string }
  | { type: "content_delta"; text: string }
  | { type: "thinking"; text: string }
  | {
      type: "claude_sdk_message"
      session_id: string
      message: unknown
    }
  | {
      type: "tool_call"
      tool_call_id: string
      title: string
      kind: string
      status: string
      content: string | null
      raw_input: string | null
      raw_output: string | null
      locations?: unknown
      meta?: unknown
      /** Present iff agent attached images (e.g. codex-acp v0.14+ image gen). */
      images?: ToolCallImageWire[]
    }
  | {
      type: "tool_call_update"
      tool_call_id: string
      title: string | null
      status: string | null
      content: string | null
      raw_input: string | null
      raw_output: string | null
      raw_output_append?: boolean
      locations?: unknown
      meta?: unknown
      /**
       * Wire-level partial update: present means "replace prior images with
       * this vec", absent means "preserve prior images". Mirrors the
       * `Option<Vec<...>>` semantics on the Rust side.
       */
      images?: ToolCallImageWire[]
    }
  | {
      type: "permission_request"
      request_id: string
      tool_call: unknown
      options: PermissionOptionInfo[]
      /** Requests waiting behind the single visible permission card. */
      queued?: number
    }
  | {
      type: "permission_queue_depth"
      depth: number
    }
  | {
      type: "permission_resolved"
      request_id: string
    }
  | {
      type: "turn_complete"
      session_id: string
      stop_reason: string
    }
  | {
      type: "auto_continuation"
      source_generation: number
      attempt: number
      reason_code: string
      evidence_kind: string
      phase: AutoContinuationInfo["phase"]
    }
  | {
      // Synthetic notification-only event (chat-channel "user message" push).
      // The frontend reducer has no case for it — it is consumed backend-side.
      type: "user_prompt_sent"
      text_preview: string
    }
  | {
      type: "session_started"
      session_id: string
    }
  | {
      /** Native session title reported by the Agent; persisted backend-side. */
      type: "session_title_updated"
      title: string
    }
  | {
      type: "conversation_linked"
      conversation_id: number
      folder_id: number
    }
  | {
      type: "conversation_status_changed"
      conversation_id: number
      status: ConversationStatus
    }
  | {
      type: "session_modes"
      modes: SessionModeStateInfo
    }
  | {
      type: "session_config_options"
      config_options: SessionConfigOptionInfo[]
      model_switch_capability?: ModelSwitchCapability
    }
  | {
      type: "selectors_ready"
    }
  | {
      type: "prompt_capabilities"
      prompt_capabilities: PromptCapabilitiesInfo
    }
  | {
      type: "fork_supported"
      supported: boolean
    }
  | {
      type: "mode_changed"
      mode_id: string
    }
  | {
      type: "plan_update"
      entries: PlanEntryInfo[]
    }
  | {
      type: "status_changed"
      status: ConnectionStatus
    }
  | {
      type: "error"
      message: string
      agent_type: string
      /** Stable backend error identifier for localization (e.g. "initialize_timeout"). */
      code: string | null
      /** Redacted, bounded diagnostic evidence for in-app disclosure. */
      details?: string | null
    }
  | {
      type: "session_load_failed"
      session_id: string
      message: string
      /** Stable backend identifier — currently `"resource_not_found"`. */
      code: string
    }
  | {
      type: "session_failure"
      record: SessionFailureRecord
    }
  | {
      type: "available_commands"
      commands: AvailableCommandInfo[]
    }
  | {
      type: "usage_update"
      used: number
      size: number
      compaction_at_tokens?: number | null
      compaction_pending?: boolean
    }
  | {
      type: "background_activity"
      session_id: string
      turns?: MessageTurn[]
      outstanding: number
      /** True when the watcher lost a terminal heartbeat; task state is unknown. */
      uncertain?: boolean
      settled?: BackgroundSettledInfo[]
      watermark: number
    }
  /**
   * A `delegate_to_agent` MCP tool call from the parent agent has spawned a
   * child sub-session and the child's prompt is in flight. Emitted as soon as
   * the broker registers the pending call. Frontend uses this to build the
   * parent ↔ child mapping for inline ToolCallBlock rendering.
   */
  | {
      type: "delegation_started"
      parent_connection_id: string
      parent_tool_use_id: string
      child_connection_id: string
      child_conversation_id: number
      agent_type: AgentType
    }
  /**
   * The child sub-session has finished (or errored / timed out / been
   * canceled). The MCP tool_result has been delivered to the parent agent;
   * frontend updates the ToolCallBlock badge from "running" to ok/err.
   */
  | {
      type: "delegation_completed"
      parent_connection_id: string
      parent_tool_use_id: string
      child_connection_id: string
      child_conversation_id: number
      /** Child agent type. Carried so a frontend that missed the
       *  `delegation_started` event (mounted mid-flight, reconnect, or
       *  snapshot replay) can bind the correct agent instead of a default. */
      agent_type: AgentType
      result: DelegationResultSummary
    }
  /**
   * The user's submitted prompt, broadcast on the connection stream so OTHER
   * clients viewing this conversation synthesize the user turn in real time.
   * The sending client renders its own optimistic turn and ignores this echo.
   * Emitted only for root sends (delegation children synthesize kickoff text
   * separately).
   */
  | {
      type: "user_message"
      message_id: string
      blocks: UserMessageBlock[]
    }
  | {
      type: "agent_input_changed"
      item: AgentInputItem
    }
  /**
   * The user submitted a live-feedback note while the agent is mid-turn (the
   * `check_user_feedback` steering path). Broadcast so every client viewing
   * this conversation renders the pending note; also captured in the snapshot.
   */
  | {
      type: "feedback_submitted"
      item: FeedbackItem
    }
  /**
   * The agent read one or more pending feedback notes via `check_user_feedback`.
   * Carries the note ids + the delivery instant; clients flip those notes to
   * `delivered` (they already hold the text from `feedback_submitted` / snapshot).
   */
  | {
      type: "feedback_consumed"
      ids: string[]
      delivered_at: string
    }
  | {
      type: "feedback_withdrawn"
      ids: string[]
    }
  /**
   * An agent called `ask_user_question`: a blocking multiple-choice prompt the
   * user must answer. Broadcast so every client renders the interactive card
   * above the input box; also captured in the snapshot for mid-turn attach.
   */
  | {
      type: "question_request"
      question_id: string
      questions: QuestionSpec[]
    }
  /**
   * A pending question was answered (from any client) or canceled (tool call
   * aborted / connection drained). Clients clear the matching card.
   */
  | {
      type: "question_resolved"
      question_id: string
    }
  | { type: "interactive_html_presented"; interaction: InteractiveHtmlState }
  | { type: "interactive_html_closed"; interaction_id: string }
  | {
      type: "channel_confirmation_requested"
      confirmation: PendingChannelConfirmationState
    }
  | {
      type: "channel_confirmation_resolved"
      confirmation_id: string
    }
  /**
   * The agent's effective settings (env vars / model provider / native config)
   * changed AFTER this connection spawned, so the running process is still on
   * its launch-time config. The frontend shows a "restart to apply" banner.
   * `stale: false` means a prior drift was reverted (the setting was changed
   * back) and the banner should clear. Mirrored into `LiveSessionSnapshot` so a
   * snapshot attach (reconnect, refresh, new tile) recovers the state.
   */
  | {
      type: "session_config_stale"
      stale: boolean
      kind: ConfigStaleKind
    }

/** Which settings surface drifted (mirror of Rust `ConfigStaleKind`), used to
 *  word the "restart to apply" banner. */
export type ConfigStaleKind = "agent_config" | "model_provider"

/** A block of a broadcast user prompt (mirror of Rust `UserMessageBlock`).
 *  Narrower than the persisted `ContentBlock`: only what a viewer needs to
 *  render the user turn. Resource/resource-link prompt blocks are folded into
 *  `text` markdown links backend-side. */
export type UserMessageBlock =
  | { type: "text"; text: string }
  | {
      type: "image"
      data: string
      mime_type: string
      uri?: string | null
    }

/**
 * Mirror of Rust `DelegationResultSummary`. `kind` discriminates Ok vs Err;
 * Ok carries `duration_ms` (broker-measured) and an optional `text_preview`
 * (≤ ~2 KiB of the child's final assistant text, so the parent card can render
 * the result inline without re-fetching the child session); Err carries a
 * stable code from the `DelegationError` taxonomy (e.g. `"timeout"`,
 * `"canceled"`).
 */
export type DelegationResultSummary =
  | { kind: "ok"; duration_ms: number; text_preview?: string | null }
  | { kind: "err"; error_code: string }

/**
 * Wire envelope for all ACP events. JSON shape is flat via Rust's serde
 * flatten: { seq, connection_id, type, ...variant fields }. Expressed in TS
 * as an intersection that distributes over the AcpEvent discriminated union,
 * so `envelope.type` narrows the variant fields just like on AcpEvent.
 *
 * `seq` is a monotonically-increasing per-connection sequence number. Phase 0
 * always emits 0 (placeholder); Phase 1 wires it to the real counter, after
 * which clients use it as a dedup anchor between snapshot fetches and the
 * live event stream (drop events with seq <= last_event_seq from snapshot).
 *
 * 所有 ACP 事件统一通过此 envelope 发出，详见 spec phase 0/1。
 */
export type EventEnvelope = {
  seq: number
  connection_id: string
  activity?: SessionActivitySnapshot | null
} & AcpEvent

export interface ProcessObservation {
  turn_generation: number
  item_id: string
  process_id: string
  checked_at: string
  output_at: string | null
  status: "running" | "completed" | "failed" | "unknown"
}

export interface SessionActivitySnapshot {
  turn_generation: number
  started_at: string | null
  text_at: string | null
  thinking_at: string | null
  tool_output_at: string | null
  tool_started_at: string | null
  retrying_since: string | null
  retry_attempt: number | null
  retry_max_attempts: number | null
  retry_reason: string | null
  retry_at?: string | null
  processes: ProcessObservation[]
  sampled_at: string
}

// --- LiveSessionSnapshot wire types (mirror src-tauri/src/acp/session_state.rs) ---

export type ToolCallStatus = "pending" | "in_progress" | "completed" | "failed"

export type ToolKind =
  | "read"
  | "edit"
  | "delete"
  | "move"
  | "search"
  | "execute"
  | "think"
  | "fetch"
  | "other"

export type ToolCallOutput =
  | { kind: "text"; content: string }
  | { kind: "error"; message: string }
  | { kind: "json"; value: unknown }

export interface ToolCallState {
  id: string
  kind: ToolKind
  label: string
  status: ToolCallStatus
  input: unknown | null
  output: ToolCallOutput | null
  content: string | null
  /** File locations affected by this tool call. Opaque pass-through. */
  locations: unknown | null
  /** ACP extensibility metadata. Opaque pass-through. */
  meta: Record<string, unknown> | null
  /**
   * Images attached to this tool call (e.g. codex-acp v0.14+ image gen).
   * Persisted on the snapshot so a frontend reconnecting mid-turn / after
   * refresh sees the same image. May be absent on older snapshots.
   */
  images?: ToolCallImageWire[]
}

export type LiveContentBlock =
  | { kind: "text"; text: string }
  | { kind: "thinking"; text: string }
  | { kind: "tool_call_ref"; tool_call_id: string }
  | { kind: "plan"; entries: unknown }
  | {
      kind: "user_input"
      message_id: string
      blocks: UserMessageBlock[]
      created_at: string
    }

export interface LiveMessage {
  id: string
  role: MessageRole
  content: LiveContentBlock[]
  started_at: string
  /** 本轮请求实际使用的模型；由本地网关从 Fusion 的响应头回传。 */
  model?: string | null
}

export interface PendingPermissionState {
  request_id: string
  tool_call_id: string
  /**
   * Raw ACP tool_call JSON forwarded from the agent (rawInput / content /
   * locations / patch / plan all preserved). Frontend's
   * `parsePermissionToolCall` consumes this directly to render the approval
   * dialog after a refresh; flattening to a description loses everything
   * except the title.
   */
  tool_call: unknown
  options: PermissionOptionInfo[]
  created_at: string
  /** Requests waiting behind the single visible permission card. */
  queued?: number
}

/**
 * Snapshot-recoverable record of an in-flight (running) sub-agent delegation,
 * keyed by `parent_tool_use_id`. Mirror of Rust `ActiveDelegationState`. Only
 * running delegations are carried here — completed ones are removed (recovered
 * instead from the child's persisted DB row via `inject_delegation_meta`, or
 * the live `DelegationProvider` binding). Unlike `active_tool_calls`, these
 * survive the parent's `TurnComplete`, so a web/server client can recover the
 * running parent↔child binding from the snapshot on any attach — even when it
 * missed the transient `delegation_started` event.
 */
export interface ActiveDelegationState {
  parent_tool_use_id: string
  child_connection_id: string
  child_conversation_id: number
  agent_type: AgentType
}

/** Lifecycle of a live-feedback note (mirror of Rust `FeedbackStatus`). */
export type FeedbackStatus = "pending" | "delivered"

/**
 * A user-submitted live-feedback ("steering") note (mirror of Rust
 * `FeedbackItem`). Turn-scoped: the backend clears the set when the next turn's
 * `user_message` arrives. `delivered_at` is set once the agent reads it.
 */
export interface FeedbackItem {
  id: string
  text: string
  created_at: string
  status: FeedbackStatus
  delivered_at?: string | null
}

export interface SessionLastError {
  message: string
  code?: string | null
  details?: string | null
}

export type UserMemoryCapabilityReason =
  | "available"
  | "not_evaluated"
  | "service_unavailable"
  | "root_unavailable"
  | "policy_disabled"
  | "agent_disabled"
  | "delegation_disabled"
  | "probe_origin"
  | "no_enabled_documents"
  | "no_readable_documents"
  | "agent_writes_disabled"
  | "memory_document_disabled"
  | "memory_document_unreadable"
  | "memory_document_read_only"
  | "candidate_state_unavailable"
  | "candidate_state_invalid"
  | "candidate_state_read_only"
  | "adapter_rejects_mcp"
  | "adapter_drops_mcp"
  | "host_bridge_unavailable"
  | "companion_missing"
  | "companion_incompatible"
  | "companion_probe_failed"
  | "companion_timeout"
  | "companion_tool_missing"

export type UserMemoryDegradedReason =
  | "memory_document_unreadable"
  | "profile_document_unreadable"
  | "soul_document_unreadable"

export interface UserMemoryCapabilityResult {
  available: boolean
  reason: UserMemoryCapabilityReason
  degradedReasons: UserMemoryDegradedReason[]
}

export interface UserMemoryCapabilities {
  readContext: UserMemoryCapabilityResult
  readDocuments: UserMemoryCapabilityResult
  confirmedAppend: UserMemoryCapabilityResult
  candidateProposal: UserMemoryCapabilityResult
}

export interface LiveSessionSnapshot {
  activity?: SessionActivitySnapshot | null
  connection_id: string
  conversation_id: number | null
  folder_id: number | null
  status: ConnectionStatus
  external_id: string | null
  live_message: LiveMessage | null
  active_tool_calls: ToolCallState[]
  pending_permission: PendingPermissionState | null
  /** Awaiting-answer `ask_user_question`, recoverable on mid-turn attach.
   *  Absent (omitted) when no question is pending. */
  interactive_html?: InteractiveHtmlState[]
  pending_question?: PendingQuestionState | null
  pending_channel_confirmation?: PendingChannelConfirmationState | null
  /** In-flight user prompt for the current turn — lets a client attaching
   *  mid-turn render the user turn. Absent (omitted) when no turn is in flight. */
  pending_user_message?: {
    message_id: string
    blocks: UserMessageBlock[]
  } | null
  /** Live sub-agent delegations recoverable from the snapshot. May be absent
   *  on older server payloads (then treated as `[]`). */
  active_delegations?: ActiveDelegationState[]
  /** Live-feedback notes for the current turn. Absent on older payloads /
   *  when empty (then treated as `[]`). */
  feedback?: FeedbackItem[]
  /** Durable running-turn inputs. Absent on older backends / when empty. */
  agent_inputs?: AgentInputItem[]
  /** Transient host-side continuation state; absent on older backends. */
  auto_continuation?: AutoContinuationInfo | null
  /** Launched but unresolved Claude background tasks. Absent means zero. */
  background_outstanding?: number
  runtime_task_activity?: import("./runtime-tasks").RuntimeTaskActivity
  /** True when background task state is unknown and must remain protected. */
  background_uncertain?: boolean
  /** Whether this agent has the `check_user_feedback` tool (fixed at launch).
   *  The frontend gates the feedback bar on this — the agent's real capability —
   *  not the (possibly later-toggled) global setting. Absent → `false`. */
  feedback_tool_available?: boolean
  /** Host-generated active-turn identity. Absent on older backends. */
  turn_generation?: number
  /** Frozen user-memory capability vector for this exact launch. */
  user_memory_capabilities?: UserMemoryCapabilities
  modes: SessionModeStateInfo | null
  current_mode: string | null
  config_options: SessionConfigOptionInfo[] | null
  model_switch_capability?: ModelSwitchCapability
  prompt_capabilities: PromptCapabilitiesInfo | null
  usage: SessionUsageUpdateInfo | null
  compaction_at_tokens?: number | null
  compaction_pending?: boolean
  fork_supported: boolean
  available_commands: AvailableCommandInfo[]
  selectors_ready: boolean
  /** Whether the running session is on stale (launch-time) config after a later
   *  settings save. Absent on older server payloads (then treated as `false`). */
  config_stale?: boolean
  /** Which settings surface drifted; present only while `config_stale`. */
  config_stale_kind?: ConfigStaleKind | null
  /** Latest unresolved runtime error, recoverable after reconnect. */
  last_error?: SessionLastError | null
  /** AIR typed session-failure table and revision watermarks. */
  session_failures?: SessionFailureRecord[]
  event_seq: number
}

export type ModelSwitchCapability = "none" | "startup_only" | "interactive"

// Connection info returned by acp_list_connections
export interface ConnectionInfo {
  id: string
  agent_type: AgentType
  status: ConnectionStatus
}

// Live connection bound to a conversation, returned by
// acp_find_connection_for_conversation. `null` means no live connection (read
// persisted detail instead of attaching). `event_seq` is the connection's
// progress at discovery time — informational only; viewers always cold-attach
// (full snapshot, no cursor), since they've applied no prior events.
export interface ConversationConnectionInfo {
  connection_id: string
  event_seq: number
}

// ACP agent info returned by acp_list_agents
export interface AcpAgentInfo {
  agent_type: AgentType
  registry_id: string
  registry_version: string | null
  name: string
  description: string
  available: boolean
  distribution_type: string
  enabled: boolean
  sort_order: number
  installed_version: string | null
  env: Record<string, string>
  config_json: string | null
  config_file_path: string | null
  opencode_auth_json: string | null
  codex_auth_json: string | null
  codex_config_toml: string | null
  cline_secrets_json: string | null
  /** Raw ~/.hermes/config.yaml text, for the Hermes panel's advanced editor. */
  hermes_config_yaml: string | null
  model_provider_id: number | null
}

// Lightweight agent status returned by acp_get_agent_status
export interface AcpAgentStatus {
  agent_type: AgentType
  available: boolean
  enabled: boolean
  installed_version: string | null
}

export interface AgentCatalogPlatform {
  id: string
  registryId: string
  displayName: string
  description: string
  status: "active" | "hidden" | "disabled" | string
  sortOrder: number
  channel: string
  recommendedVersion: string
  minimumSafeVersion: string
  defaultUpdatePolicy: string
}

export interface AgentCatalogSnapshot {
  schemaVersion: number
  revision: number
  generatedAt: string
  platforms: AgentCatalogPlatform[]
  tools: unknown[]
}

export interface AgentCatalogView {
  snapshot: AgentCatalogSnapshot
  stale: boolean
  etag: string | null
}

export interface AgentInstallation {
  id: number
  agent_type: string
  registry_id: string
  version: string
  platform: string
  status: string
  delivery_kind: string
  artifact_id: string | null
  source_key: string | null
  expected_sha256: string | null
  verified: boolean
  failure_code: string | null
  installed_at: string | null
  verified_at: string | null
  activated_at: string | null
  last_successful_launch_at: string | null
  created_at: string
  updated_at: string
}

export interface AgentVersionInventory {
  agentType: AgentType
  registryId: string
  activeVersion: string | null
  pinnedVersion: string | null
  lastKnownGoodVersion: string | null
  updateChannel: string
  updatePolicy: string
  catalogRevision: number
  activationGeneration: number
  installations: AgentInstallation[]
}

export interface AgentVersionCenterSnapshot {
  catalog: AgentCatalogView
  agents: AgentVersionInventory[]
  toolSettings: unknown[]
  toolInstallations: unknown[]
}

export interface AgentVersionHistoryItem {
  id: string
  version: string
  title: string
  notesMarkdown: string
  channel: string
  lifecycleStatus: string
  securityStatus: string
  updatePolicy: string
  publishedAt: string | null
  rolloutEligible: boolean
  recommended: boolean
  minimumSafe: boolean
  pinnable: boolean
  deliveryKind: string
  artifactId: string
}

export interface AgentVersionHistory {
  items: AgentVersionHistoryItem[]
}

export interface AgentVersionOperationResult {
  agentType: AgentType
  version: string
  catalogRevision: number
  activationState?: "active" | "pending"
}

export type AgentSkillScope = "global" | "project"
export type AgentSkillLayout = "markdown_file" | "skill_directory"
export type AgentSkillSyncMode = "symlink" | "copy"

export interface AgentSkillLocation {
  scope: AgentSkillScope
  path: string
  exists: boolean
}

export interface AgentSkillItem {
  id: string
  name: string
  scope: AgentSkillScope
  layout: AgentSkillLayout
  path: string
  description: string | null
  routing: SkillRoutingCard | null
  routing_status: SkillRoutingStatus
  routing_error: string | null
  enabled: boolean
  copy_mode: boolean
  read_only: boolean
  /** Installed from the official skill market: content edits are refused,
   * while enable/disable and uninstall stay available. */
  official: boolean
  /** True when iyw-claw Skill Market manages this skill's source directory. */
  market_managed?: boolean
}

export type SkillRoutingStatus = "valid" | "missing" | "invalid"

export interface SkillRoutingCard {
  capability: string
  coreTriggers: string[]
  exclusions: string[]
  aliases: string[]
  invocation: string
}

export interface AgentSkillFile {
  path: string
  contentBase64: string
}

export interface AgentSkillsListResult {
  supported: boolean
  message: string | null
  locations: AgentSkillLocation[]
  skills: AgentSkillItem[]
}

export interface AgentSkillContent {
  skill: AgentSkillItem
  content: string
}

export type SkillInventoryOwnership =
  | "iyw_managed"
  | "market"
  | "plugin"
  | "agent_builtin"
  | "manual"

export type SkillInventoryStatus =
  | "installed_active"
  | "installed_inactive"
  | "partial"
  | "agent_builtin"
  | "duplicate"
  | "conflict"
  | "stale_market_record"
  | "blocked"
  | "out_of_sync"
  | "unreadable"

export interface SkillObservedLocation {
  root: string
  path: string
  agentTypes: AgentType[]
  enabled: boolean
  projectionSource: string | null
}

export interface SkillObservation {
  skillId: string
  name: string
  description: string | null
  routing: SkillRoutingCard | null
  routingStatus: SkillRoutingStatus
  routingError: string | null
  scope: AgentSkillScope
  layout: AgentSkillLayout
  canonicalPath: string
  contentTreeHash: string | null
  hashError: string | null
  ownership: SkillInventoryOwnership
  readOnly: boolean
  marketSkillId: string | null
  installedVersion: string | null
  marketContentSha256: string | null
  marketContentMatches: boolean | null
  pluginSlug: string | null
  pluginComponentKey: string | null
  dependencies: string[]
  locations: SkillObservedLocation[]
}

export interface SkillAgentState {
  agentType: AgentType
  requestedEnabled: boolean | null
  effectiveEnabled: boolean
  actualEnabled: boolean
  requiredBy: string[]
  blockedReasons: string[]
  locationCount: number
}

export interface LogicalSkillInventoryItem {
  skillId: string
  scope: AgentSkillScope
  name: string
  description: string | null
  routing: SkillRoutingCard | null
  routingStatus: SkillRoutingStatus
  routingError: string | null
  routingDescriptionChars: number
  routingDescriptionOverLimit: boolean
  status: SkillInventoryStatus
  duplicate: boolean
  conflict: boolean
  localOnly: boolean
  pluginAvailable: boolean
  staleMarketRecord: boolean
  dependencies: string[]
  observations: SkillObservation[]
  agentStates: SkillAgentState[]
}

export interface SkillAgentDescriptionBudget {
  agentType: AgentType
  skillCount: number
  usedChars: number
  softLimitChars: number
  overSoftLimit: boolean
}

export interface SkillInventorySnapshot {
  revision: string
  workspacePath: string | null
  skills: LogicalSkillInventoryItem[]
  descriptionBudgets: SkillAgentDescriptionBudget[]
}

export interface SkillActivationSetRequest {
  skillId: string
  scope: AgentSkillScope
  workspacePath?: string | null
  agentType: AgentType
  enabled: boolean
  syncMode?: AgentSkillSyncMode | null
  expectedRevision?: string | null
}

export interface SkillActivationSetResult {
  skillId: string
  scope: AgentSkillScope
  agentType: AgentType
  requestedEnabled: boolean
  effectiveEnabled: boolean
  actualEnabled: boolean
  status: "in_sync" | "out_of_sync"
  error: string | null
  revision: string
}

export interface SkillTakeOverRequest {
  skillId: string
  sourcePath: string
  workspacePath?: string | null
  agentType: AgentType
  syncMode?: AgentSkillSyncMode | null
  expectedRevision?: string | null
}

export interface SkillReconcileRequest {
  workspacePath?: string | null
  agentType?: AgentType | null
}

export interface SkillMutationResult {
  status: "in_sync" | "out_of_sync"
  error: string | null
  snapshot: SkillInventorySnapshot
}

/**
 * Built-in expert skills, sourced from obra/superpowers and bundled into
 * the iyw-claw binary. Experts live in a central store at `~/.iyw-claw/skills/`
 * and are linked into agent skill directories on demand.
 */
export interface ExpertMetadata {
  id: string
  category: string
  package_type: "skill" | "expert"
  dependencies: string[]
  icon: string | null
  sort_order: number
  display_name: Record<string, string>
  description: Record<string, string>
  bundled_hash: string
}

export interface ExpertListItem {
  metadata: ExpertMetadata
  installed_centrally: boolean
  user_modified: boolean
  central_path: string
}

export type ExpertLinkState =
  | "not_linked"
  | "linked_to_iyw_claw"
  | "linked_elsewhere"
  | "blocked_by_real_directory"
  | "broken"

export interface ExpertInstallStatus {
  expertId: string
  agentType: AgentType
  state: ExpertLinkState
  linkPath: string
  targetPath: string | null
  expectedTargetPath: string
  copyMode: boolean
}

/** A single enable/disable request for one (skill, agent) pair. For office
 *  tools, `expertId` carries the office skill id. */
export interface LinkOp {
  expertId: string
  agentType: AgentType
  enable: boolean
}

/** Per-op outcome of a batch apply. A failed op never aborts the rest. */
export interface LinkOpResult {
  expertId: string
  agentType: AgentType
  ok: boolean
  /** Present on a successful enable; null for disables and failures. */
  status: ExpertInstallStatus | null
  error: string | null
}

export type ManagedSkillFamily =
  | "experts"
  | "office_tools"
  | "internet_tools"
  | "codex_native"
  | "computer_use"

export interface ManagedSkillGlobalState {
  expertsEnabled: boolean
  officeToolsEnabled: boolean
  internetToolsEnabled: boolean
  codexNativeEnabled: boolean
}

export interface ManagedSkillState {
  skillId: string
  enabled: boolean
  ready: boolean
}

export interface ManagedSkillFamilyState {
  family: ManagedSkillFamily
  allEnabled: boolean
  skills: ManagedSkillState[]
}

export interface ManagedSkillSyncReport {
  family: ManagedSkillFamily
  enabled: boolean
  skillId?: string | null
  results: LinkOpResult[]
  touchedAgents: AgentType[]
}

export interface OfficecliInfo {
  installed: boolean
  version: string | null
  path: string | null
  compatible: boolean
  updateRequired: boolean
  // Set when the binary file is present (`installed = true`) but running it
  // failed — e.g. a missing system library (libicu) on a slim Linux server.
  // Carries an actionable diagnostic; null when officecli runs fine.
  runtimeError: string | null
}

export interface OfficecliSkill {
  id: string
  category: string
  icon: string
  sortOrder: number
  displayName: Record<string, string>
  description: Record<string, string>
  installedCentrally: boolean
}

export interface SkillSyncReport {
  synced: number
  errors: string[]
}

export type InternetToolId = "agent_reach" | "opencli"
export type InternetToolStatus =
  | "installed"
  | "update_available"
  | "not_runnable"
  | "not_installed"

export interface InternetToolInfo {
  id: InternetToolId
  status: InternetToolStatus
  installed: boolean
  version: string | null
  expectedVersion: string
  path: string | null
  runtimeError: string | null
}

export type InternetChannelHealth = "ok" | "warn" | "error" | "off"

export interface InternetChannelStatus {
  id: string
  status: InternetChannelHealth
  name: string
  message: string
  tier: number
  backends: string[]
  activeBackend: string | null
}

export interface InternetToolSkill {
  id: string
  source: InternetToolId
  installedCentrally: boolean
}

export interface InternetSkillSyncReport {
  synced: number
  skillIds: string[]
  errors: string[]
}

export interface OpencliDoctorResult {
  ok: boolean
  status: string
  message: string
}

export type AgentReachConfigKey =
  | "proxy"
  | "github_token"
  | "groq_key"
  | "openai_key"
  | "twitter_cookies"
  | "youtube_cookies"
  | "xhs_cookies"

export type SupportedBrowser = "chrome" | "edge" | "firefox" | "brave" | "opera"

export type AgentReachChannel =
  | "twitter"
  | "xiaoyuzhou"
  | "xueqiu"
  | "xiaohongshu"
  | "reddit"
  | "bilibili"
  | "linkedin"

export interface SystemProxySettings {
  enabled: boolean
  proxy_url: string | null
}

export type AppLocale = "en" | "zh_cn"
export type LanguageMode = "system" | "manual"

export interface SystemLanguageSettings {
  mode: LanguageMode
  language: AppLocale
}

export interface SystemRenderingSettings {
  disable_hardware_acceleration: boolean
}

export interface SkillAutoUpdateSettings {
  enabled: boolean
}

// --- iyw Account ---

export interface IywAccountProfile extends IywAccountSessionDetails {
  logged_in: boolean
  user_id: string | null
  name: string | null
  nick_name: string | null
  phone: string | null
  avatar_url: string | null
  org_name: string | null
  org_logo_url: string | null
  balance_points: number | null
  balance_expiry_time: string | null
}

export interface IywWechatQrcode {
  qrcode_url: string
  qr_token: string
}

export type IywWechatPollingStatus = "pending" | "success"

export interface IywWechatPollingResult {
  status: IywWechatPollingStatus
  profile: IywAccountProfile | null
}

// --- Logging ---

export type LogLevel = "off" | "error" | "warn" | "info" | "debug" | "trace"

/** A per-target level override, e.g. `iyw_claw_lib::acp` at `debug` while the
 * global level stays `info`. `target` is a tracing target (a Rust module path). */
export interface TargetDirective {
  target: string
  level: LogLevel
}

export interface LogSettings {
  level: LogLevel
  /** Omitted by the backend when empty; treat `undefined` as `[]`. */
  targets?: TargetDirective[]
}

/** What the Logs settings UI reads: the persisted level + per-target overrides,
 * plus whether an env var (IYW_CLAW_LOG/RUST_LOG) currently locks the controls
 * (env owns the live level). */
export interface LogSettingsView {
  level: LogLevel
  targets: TargetDirective[]
  env_locked: boolean
  logs_dir: string
}

/** One enclosing span in an event's scope: its name + recorded fields. Ordered
 * root→leaf in `LogRecord.spans`. */
export interface SpanInfo {
  name: string
  fields: Record<string, string>
}

/** One captured log event. `level` is tracing's uppercase string
 * ("ERROR".."TRACE"); `target` is the emitting module path. `fields` holds the
 * event's own key-value fields and `spans` the enclosing span chain; both are
 * empty for plain-message logs. */
export interface LogRecord {
  seq: number
  timestamp_ms: number
  level: string
  target: string
  message: string
  fields: Record<string, string>
  spans: SpanInfo[]
}

export interface LogFileInfo {
  name: string
  size_bytes: number
  modified_ms: number
}

// --- Version Control ---

export interface GitCredentials {
  username: string
  password: string
}

export interface GitDetectResult {
  installed: boolean
  version: string | null
  path: string | null
}

export interface GitSettings {
  custom_path: string | null
}

export interface GitHubAccount {
  id: string
  server_url: string
  username: string
  scopes: string[]
  avatar_url: string | null
  is_default: boolean
  created_at: string
}

export interface GitHubAccountsSettings {
  accounts: GitHubAccount[]
}

export interface GitHubTokenValidation {
  success: boolean
  username: string | null
  scopes: string[]
  avatar_url: string | null
  message: string | null
}

export type McpAppType =
  | "claude_code"
  | "codex"
  | "gemini"
  | "open_claw"
  | "open_code"
  | "cline"
  | "hermes"
  | "code_buddy"
  | "kimi_code"
  | "grok"

export interface LocalMcpServer {
  id: string
  spec: Record<string, unknown>
  apps: McpAppType[]
  enabled: boolean
  display_name: string | null
  description: string | null
  missing_config: string[]
  sources: ManagedMcpCatalogSource[]
}

export interface ManagedMcpCatalogSource {
  kind: "plugin" | string
  ownerId: string
  ownerName: string
  version: string
  componentKey: string
  requiredSkillKeys: string[]
  platforms?: string[]
  templateSpec: Record<string, unknown>
}

export interface McpMarketplaceProvider {
  id: string
  name: string
  description: string
}

export interface McpMarketplaceItem {
  provider_id: string
  server_id: string
  name: string
  description: string
  homepage: string | null
  remote: boolean
  verified: boolean
  icon_url: string | null
  latest_version: string | null
  protocols: string[]
  owner: string | null
  namespace: string | null
  downloads: number | null
  score: number | null
  is_deployed: boolean | null
}

export interface McpMarketplaceInstallParameter {
  key: string
  label: string
  description: string | null
  required: boolean
  secret: boolean
  kind: string
  default_value: unknown | null
  placeholder: string | null
  enum_values: string[]
  location: string | null
}

export interface McpMarketplaceInstallOption {
  id: string
  protocol: string
  label: string
  description: string | null
  spec: Record<string, unknown>
  parameters: McpMarketplaceInstallParameter[]
}

export interface McpMarketplaceServerDetail {
  provider_id: string
  server_id: string
  name: string
  description: string
  homepage: string | null
  remote: boolean
  verified: boolean
  icon_url: string | null
  latest_version: string | null
  protocols: string[]
  owner: string | null
  namespace: string | null
  downloads: number | null
  score: number | null
  is_deployed: boolean | null
  default_option_id: string | null
  install_options: McpMarketplaceInstallOption[]
  spec: Record<string, unknown>
}

export interface FolderCommand {
  id: number
  folder_id: number
  name: string
  command: string
  sort_order: number
  created_at: string
  updated_at: string
}

export interface QuickMessage {
  id: number
  title: string
  content: string
  sort_order: number
  created_at: string
  updated_at: string
}

export interface ScenarioCategory {
  id: string
  key: string
  displayName: string
  icon: string | null
  sortOrder: number
}

export interface ScenarioVariable {
  key: string
  label: string
  type: "input" | "select"
  options?: string[]
  defaultValue?: string
  required?: boolean
  allowCustom?: boolean
  placeholder?: string
}

export interface Scenario {
  id: string
  categoryKey: string
  slug: string
  displayName: string
  summary: string
  promptTemplate: string
  /** Optional for compatibility with older Fusion catalog responses. */
  variables?: ScenarioVariable[]
  skillPackageId: string
  skillPackageSlug: string
  skillPackageVersion: string
  /** Hide the injected Skill invocation from the user-facing composer and message. */
  hideSkillReference?: boolean
  icon: string | null
  tone: string | null
  sortOrder: number
}

export interface ScenarioCatalog {
  revision: string
  categories: ScenarioCategory[]
  scenarios: Scenario[]
}

export interface GitStatusEntry {
  status: string
  file: string
}

export type GitResetMode = "soft" | "mixed" | "hard" | "keep"

export interface GitBranchList {
  local: string[]
  remote: string[]
  worktree_branches: string[]
}

/**
 * State of a working tree's HEAD (mirrors Rust `GitHeadInfo`). Distinguishes a
 * non-repo, a detached HEAD, and being on a branch — the branch-only
 * `getGitBranch` contract collapsed the last two into `null`, hiding git
 * operations for detached repos (issue #279).
 */
export interface GitHeadInfo {
  is_repo: boolean
  /** Branch name when on a branch (incl. unborn); null when detached or non-repo. */
  branch: string | null
  detached: boolean
  /** Short commit hash, present when detached. */
  short_sha: string | null
}

/**
 * Where a branch is checked out, resolved against registered folders (mirrors
 * Rust `WorktreeResolution`). `path` is the canonical worktree/main-tree path
 * hosting the branch, or null when it is not checked out in any worktree.
 * `folder_id` is the registered folder owning that path, or null for an
 * external/unregistered worktree. Drives the branch selector's navigate-vs-
 * checkout decision.
 */
export interface WorktreeResolution {
  path: string | null
  folder_id: number | null
}

export interface GitConflictInfo {
  has_conflicts: boolean
  conflicted_files: string[]
  operation: string
  upstream_commit?: string | null
}

export interface GitPullResult {
  updated_files: number
  conflict?: GitConflictInfo | null
}

export interface GitPushResult {
  pushed_commits: number
  upstream_set: boolean
}

export interface GitPushInfo {
  branch: string
  remotes: GitRemote[]
  tracking_remote: string | null
}

export interface GitMergeResult {
  merged_commits: number
  conflict?: GitConflictInfo | null
}

export interface GitRebaseResult {
  message: string
  conflict?: GitConflictInfo | null
}

export interface GitConflictFileVersions {
  base: string
  ours: string
  theirs: string
  merged: string
}

export interface GitCommitResult {
  committed_files: number
}

export interface GitRemote {
  name: string
  url: string
}

export interface GitStashEntry {
  index: number
  message: string
  branch: string
  date: string
  ref_name: string
}

export type FileTreeNode =
  | { kind: "file"; name: string; path: string }
  | { kind: "dir"; name: string; path: string; children: FileTreeNode[] }

export interface DirectoryEntry {
  name: string
  path: string
  hasChildren: boolean
}

export interface DirectoryItem {
  name: string
  path: string
  isDir: boolean
  hasChildren: boolean
  size: number | null
}

export interface UploadAttachmentResult {
  path: string
  name: string
  size: number
  mimeType: string | null
}

export interface FilePreviewContent {
  path: string
  content: string
  truncated: boolean
}

export interface FileEditContent {
  path: string
  content: string
  etag: string
  mtime_ms: number | null
  readonly: boolean
  line_ending: "lf" | "crlf" | "mixed" | "none"
}

export interface FileSaveResult {
  path: string
  etag: string
  mtime_ms: number | null
  readonly: boolean
  line_ending: "lf" | "crlf" | "mixed" | "none"
}

export interface WorkspaceGitEntry {
  path: string
  status: string
  additions: number
  deletions: number
}

export type WorkspaceDelta =
  | { kind: "tree_replace"; nodes: FileTreeNode[] }
  | { kind: "git_replace"; entries: WorkspaceGitEntry[] }
  | { kind: "meta"; reason: string }

export interface WorkspaceDeltaEnvelope {
  seq: number
  kind: "fs_delta" | "git_delta" | "meta" | "resync_hint" | string
  payload: WorkspaceDelta[]
  requires_resync: boolean
  changed_paths?: string[]
}

export interface WorkspaceStateEvent {
  root_path: string
  seq: number
  version: number
  kind: "fs_delta" | "git_delta" | "meta" | "resync_hint" | string
  payload: WorkspaceDelta[]
  requires_resync: boolean
  changed_paths?: string[]
}

export interface WorkspaceSnapshotResponse {
  root_path: string
  seq: number
  version: number
  full: boolean
  tree_snapshot: FileTreeNode[] | null
  git_snapshot: WorkspaceGitEntry[] | null
  deltas: WorkspaceDeltaEnvelope[]
  degraded: boolean
  is_git_repo: boolean
}

export interface GitLogResult {
  entries: GitLogEntry[]
  has_upstream: boolean
}

export interface GitLogEntry {
  hash: string
  full_hash: string
  author: string
  date: string
  message: string
  files: GitLogFileChange[]
  pushed: boolean | null
}

export interface GitLogFileChange {
  path: string
  status: string
  additions: number
  deletions: number
}

// Terminal types
export interface TerminalInfo {
  id: string
  title: string
}

export interface TerminalEvent {
  terminal_id: string
  data: string
}

export interface TokenBreakdown {
  input: number
  output: number
  cache_input: number
  cache_output: number
}

export interface DailyTokenStats {
  date: string
  breakdown: TokenBreakdown
  total: number
}

// Preflight check types
export type FixActionKind =
  | "open_url"
  | "redownload_binary"
  | "retry_connection"
  | "open_agents_settings"
  | "install_opencode_plugins"
  | "install_uv"

export interface FixAction {
  label: string
  kind: FixActionKind
  payload: string
}

export type CheckStatus = "pass" | "fail" | "warn"

export interface CheckItem {
  check_id: string
  label: string
  status: CheckStatus
  message: string
  fixes: FixAction[]
}

export interface PreflightResult {
  agent_type: AgentType
  agent_name: string
  passed: boolean
  checks: CheckItem[]
}

// ─── OpenCode Plugins ───

export type PluginStatus = "installed" | "missing"

export interface PluginInfo {
  name: string
  declared_spec: string
  installed_version: string | null
  status: PluginStatus
}

export interface PluginCheckSummary {
  config_path: string
  cache_dir: string
  plugins: PluginInfo[]
  has_project_config_hint: boolean
}

// ─── OpenCode Provider Catalog (models.dev) ───

/** A model entry under a catalog provider, normalized from models.dev. */
export interface OpenCodeCatalogModel {
  id: string
  name: string
  reasoning: boolean
  tool_call: boolean
  context: number | null
  cost_in: number | null
  cost_out: number | null
}

/**
 * One provider from the models.dev catalog (the same registry OpenCode reads).
 * `auth_kind` is `"oauth"` for providers OpenCode signs into via a browser flow
 * (ChatGPT, GitHub Copilot, GitLab Duo), `"api"` otherwise.
 */
export interface OpenCodeCatalogProvider {
  id: string
  name: string
  npm: string | null
  env: string[]
  doc: string | null
  auth_kind: "api" | "oauth"
  models: OpenCodeCatalogModel[]
}

export type PluginInstallEventKind = "started" | "log" | "completed" | "failed"

export interface PluginInstallEvent {
  task_id: string
  kind: PluginInstallEventKind
  payload: string
}

export type AgentInstallEventKind =
  | "started"
  | "log"
  | "progress"
  | "completed"
  | "failed"

export interface AgentInstallEvent {
  task_id: string
  kind: AgentInstallEventKind
  payload: string
}

export type OfficecliInstallEventKind =
  | "started"
  | "log"
  | "completed"
  | "failed"

export interface OfficecliInstallEvent {
  task_id: string
  kind: OfficecliInstallEventKind
  payload: string
}

// ─── Managed runtime bootstrap (Node.js / Git / uv) ───

export type RuntimeBootstrapEventKind =
  | "started"
  | "log"
  | "progress"
  | "completed"
  | "failed"

export type RuntimeBootstrapComponent = "node" | "git" | "uv"

export interface RuntimeBootstrapEvent {
  task_id: string
  kind: RuntimeBootstrapEventKind
  component: RuntimeBootstrapComponent | null
  percent: number | null
  payload: string
}

export type RuntimeComponentStatus =
  | "ready"
  | "installed"
  | "skipped"
  | "deferred"
  | "failed"

export interface RuntimeComponentReport {
  status: RuntimeComponentStatus
  detail: string | null
}

export interface RuntimeBootstrapReport {
  node: RuntimeComponentReport
  git: RuntimeComponentReport
  uv: RuntimeComponentReport
}

// ─── Managed bootstrap plan / initialization status ───
// 与 Rust `version_center::installer::init` 的 wire 格式保持一致。

export type BootstrapInitPhase =
  | "not_started"
  | "resolving"
  | "downloading"
  | "verifying"
  | "staging"
  | "activating"
  | "health_check"
  | "ready"
  | "degraded"
  | "retryable"
  | "blocked"

export interface BootstrapInitEvent {
  taskId: string
  phase: BootstrapInitPhase
  /** Aggregated environment preparation progress, when supplied by the helper. */
  percent?: number | null
  component?: string | null
  downloaded?: number | null
  total?: number | null
  rateBps?: number | null
  etaSecs?: number | null
  message: string
}

export interface BootstrapComponentStatus {
  componentId: string
  componentKind: string
  version: string
  installed: boolean
  active: boolean
  phase: BootstrapInitPhase
  lastError?: string | null
}

export interface PendingActivation {
  componentId: string
  componentKind: string
  version: string
  createdAt: string
  /** IR-005：激活参数随记录保存，消费侧离线即可完成激活。 */
  policy?: string | null
  revision?: number | null
}

export interface BootstrapInitStatusReport {
  phase: BootstrapInitPhase
  components: BootstrapComponentStatus[]
  offline: boolean
  writerBusy: boolean
  pendingActivations: PendingActivation[]
  manifestGeneration: number
  digest: string
  migrated: boolean
}
// ─── Chat Channels ───

export type ChannelType =
  | "lark"
  | "wecom"
  | "wecom_ai_bot"
  | "wecom_agent"
  | "weixin"
  | "dingtalk"

// ── WeCom (企业微信) auth via wecom-cli ───

export interface WecomAuthStatus {
  cli_installed: boolean
  authorized: boolean
  /** Whether the `wecom-cli init` process that receives the scan is alive. */
  auth_process_running: boolean
  /** Why that process exited, when it exited without authorizing. */
  auth_process_error: string | null
}

export interface WecomAuthStart {
  auth_url: string
}

/** One configured event-notification webhook sink. */
export interface WebhookConfig {
  url: string
  enabled: boolean
}

export interface ChatNaturalRouterConfig {
  enabled: boolean
  apiUrl: string
  model: string
  timeoutMs: number
  minConfidence: number
  hasApiKey: boolean
}

export type ChatNaturalRouterConfigInput = Omit<
  ChatNaturalRouterConfig,
  "hasApiKey"
>

export type ChannelConnectionStatus =
  | "connected"
  | "connecting"
  | "disconnected"
  | "error"

/** Desired state (`enabled`) is separate from runtime connectivity. */
export type ChannelRuntimeStatus =
  | "saved"
  | "connecting"
  | "connected"
  | "error"
  | "disconnected"

export interface ChatChannelInfo {
  id: number
  name: string
  channel_type: ChannelType
  enabled: boolean
  config_json: string
  event_filter_json: string | null
  daily_report_enabled: boolean
  daily_report_time: string | null
  runtime_status: ChannelRuntimeStatus
  last_error: string | null
  last_error_at: string | null
  last_connected_at: string | null
  target_registration_error: string | null
  created_at: string
  updated_at: string
}

export interface ChannelStatusInfo {
  channel_id: number
  name: string
  channel_type: ChannelType
  status: ChannelConnectionStatus
}

export interface ChatChannelMessageLog {
  id: number
  channel_id: number
  direction: "outbound" | "inbound"
  message_type: string
  content_preview: string
  status: "sent" | "failed"
  error_detail: string | null
  trace_id: string | null
  provider_message_id: string | null
  created_at: string
}

/** One stage of the channel readiness state machine (camelCase wire). */
export interface ReadinessStage {
  key: string
  ok: boolean
  error: string | null
}

/** Per-channel readiness report (camelCase wire). */
export interface ChannelReadinessReport {
  channelId: number
  name: string
  channelType: ChannelType
  enabled: boolean
  runtimeStatus: ChannelRuntimeStatus
  transportConnected: boolean
  callbackVerified: boolean
  saved: boolean
  credentialReady: boolean
  inboundVerified: boolean
  workspaceReady: boolean
  agentReady: boolean
  gatewayReady: boolean
  roundtripReady: boolean
  errorCode: string | null
  errorMessage: string | null
  lastError: string | null
  lastErrorAt: string | null
  lastConnectedAt: string | null
  lastInboundAt: string | null
  inboundCount: number
  stages: ReadinessStage[]
}

/** Full-loop roundtrip probe result (camelCase wire). */
export interface RoundtripResult {
  probeTraceId: string
  enqueued: boolean
  outboundCount: number
  verified: boolean
  details: string[]
}

/** Result of a quick check or full-loop diagnostic (camelCase wire). */
export interface ChannelDiagnostic {
  diagnosticId: string
  channelId: number
  kind: "quick" | "full"
  startedAt: string
  finishedAt: string
  readiness: ChannelReadinessReport
  roundtrip: RoundtripResult | null
}

export interface ModelProviderInfo {
  id: number
  name: string
  api_url: string
  api_key: string
  api_key_masked: string
  agent_type: AgentType
  /**
   * Model value, interpretation depends on agent_type:
   * - claude_code: JSON string of {main, reasoning, haiku, sonnet, opus}
   * - codex / gemini / others: plain model name string
   */
  model: string | null
  created_at: string
  updated_at: string
}

/** Result of `updateModelProvider` (mirror of Rust `UpdateModelProviderResult`):
 *  the updated provider plus how many running sessions the credential/model
 *  cascade left on stale (launch-time) config — for the settings-side
 *  "N sessions need restart" toast. */
export interface UpdateModelProviderResult {
  provider: ModelProviderInfo
  affectedRunningSessions: number
}

export interface ClaudeProviderModel {
  main?: string
  reasoning?: string
  haiku?: string
  sonnet?: string
  opus?: string
  /** ANTHROPIC_CUSTOM_MODEL_OPTION — id of a custom entry appended to the
   *  in-session /model picker (e.g. a model the gateway serves). */
  customOption?: string
  /** ANTHROPIC_CUSTOM_MODEL_OPTION_NAME — display name for that entry. */
  customOptionName?: string
  /** ANTHROPIC_CUSTOM_MODEL_OPTION_DESCRIPTION — description for that entry. */
  customOptionDescription?: string
}

export function parseClaudeProviderModel(
  raw: string | null
): ClaudeProviderModel {
  if (!raw) return {}
  try {
    const parsed = JSON.parse(raw)
    if (!parsed || typeof parsed !== "object") return {}
    const out: ClaudeProviderModel = {}
    const keys: (keyof ClaudeProviderModel)[] = [
      "main",
      "reasoning",
      "haiku",
      "sonnet",
      "opus",
      "customOption",
      "customOptionName",
      "customOptionDescription",
    ]
    for (const k of keys) {
      const v = (parsed as Record<string, unknown>)[k]
      if (typeof v === "string" && v.trim()) out[k] = v.trim()
    }
    return out
  } catch {
    return {}
  }
}

export function serializeClaudeProviderModel(
  obj: ClaudeProviderModel
): string | null {
  const cleaned: ClaudeProviderModel = {}
  if (obj.main?.trim()) cleaned.main = obj.main.trim()
  if (obj.reasoning?.trim()) cleaned.reasoning = obj.reasoning.trim()
  if (obj.haiku?.trim()) cleaned.haiku = obj.haiku.trim()
  if (obj.sonnet?.trim()) cleaned.sonnet = obj.sonnet.trim()
  if (obj.opus?.trim()) cleaned.opus = obj.opus.trim()
  if (obj.customOption?.trim()) cleaned.customOption = obj.customOption.trim()
  if (obj.customOptionName?.trim())
    cleaned.customOptionName = obj.customOptionName.trim()
  if (obj.customOptionDescription?.trim())
    cleaned.customOptionDescription = obj.customOptionDescription.trim()
  return Object.keys(cleaned).length === 0 ? null : JSON.stringify(cleaned)
}

// --- Announcements ---

export interface AnnouncementItem {
  id: string
  title: string
  summary?: string
  content: string
  contentFormat: "plain" | "html" | string
  level: "info" | "success" | "warning" | "error" | string
  sortOrder?: number
  publishAt: string
  expireAt?: string | null
}

export interface AnnouncementState {
  read: Record<string, number>
  dismissed: Record<string, string>
}
