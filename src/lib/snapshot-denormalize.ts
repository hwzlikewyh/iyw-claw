import type { InteractiveHtmlState } from "@/lib/types"
import { liveTurnStartedAt } from "@/lib/turn-duration"
import {
  observeSessionActivity,
  type ObservedSessionActivity,
} from "@/lib/session-activity"
import type {
  ActiveDelegationState,
  AutoContinuationInfo,
  AgentInputItem,
  AvailableCommandInfo,
  ConfigStaleKind,
  ConnectionStatus,
  LiveContentBlock as WireLiveContentBlock,
  LiveMessage as WireLiveMessage,
  LiveSessionSnapshot,
  PendingChannelConfirmationState,
  PendingQuestionState,
  PromptCapabilitiesInfo,
  SessionConfigOptionInfo,
  SessionFailureRecord,
  SessionModeStateInfo,
  SessionUsageUpdateInfo,
  ToolCallState,
} from "@/lib/types"

import type {
  LiveContentBlock as LocalLiveContentBlock,
  LiveMessage as LocalLiveMessage,
  PendingPermission,
  PendingUserMessage,
  ToolCallInfo,
} from "@/contexts/acp-connections-context"

/**
 * Snapshot-derived subset of ConnectionState. Fields not present here
 * (pendingQuestion, claudeApiRetry, contextKey, agentType, workingDir) are
 * frontend-only or set elsewhere and must not be touched
 * by HYDRATE_FROM_SNAPSHOT.
 */
export interface SnapshotPatch {
  activity?: ObservedSessionActivity | null
  // Carries the snapshot's source connection_id so the reducer can reject
  // applying it when the connection at the target contextKey was
  // disconnected and replaced (different connectionId) between the
  // snapshot fetch start and its async response. Without this guard the
  // eventSeq race window allows an old connection's snapshot to overwrite
  // a freshly-started replacement at the same contextKey.
  connectionId: string
  status: ConnectionStatus
  sessionId: string | null
  modes: SessionModeStateInfo | null
  configOptions: SessionConfigOptionInfo[] | null
  modelSwitchCapability: import("@/lib/types").ModelSwitchCapability
  availableCommands: AvailableCommandInfo[] | null
  usage: SessionUsageUpdateInfo | null
  compactionAtTokens: number | null
  compactionPending: boolean
  liveMessage: LocalLiveMessage | null
  pendingPermission: PendingPermission | null
  /** Awaiting-answer multiple-choice `ask_user_question` carried by the
   *  snapshot, so a client attaching mid-turn re-renders the card. `null` when
   *  no question is pending. (Distinct from the frontend-only free-text
   *  `pendingQuestion`, which is NOT in the snapshot.) */
  pendingAskQuestion: PendingQuestionState | null
  interactiveHtml: InteractiveHtmlState[]
  pendingChannelConfirmation: PendingChannelConfirmationState | null
  /** In-flight user prompt carried by the snapshot, so a client attaching
   *  mid-turn can synthesize the user turn (Bug-2 / cross-client viewing).
   *  `null` when no turn is in flight. */
  pendingUserMessage: PendingUserMessage | null
  promptCapabilities: PromptCapabilitiesInfo | null
  selectorsReady: boolean
  supportsFork: boolean
  /** Whether the running session is on stale (launch-time) config — recovered
   *  from the snapshot so a reconnect/refresh/new tile sees the banner state
   *  that the one-shot `session_config_stale` event won't replay. */
  configStale: boolean
  configStaleKind: ConfigStaleKind | null
  backgroundOutstanding: number
  runtimeTaskActivity?: import("./runtime-tasks").RuntimeTaskActivity | null
  backgroundUncertain: boolean
  lastError: string | null
  lastErrorDetails: string | null
  sessionFailures: SessionFailureRecord[]
  eventSeq: number
  /** Live sub-agent delegations carried by the snapshot. Consumed directly at
   *  the attach call sites to re-seed `DelegationProvider` bindings (see
   *  `seedDelegationsFromSnapshot`); the reducer does not store this on
   *  ConnectionState. `[]` when the server omitted the field. */
  activeDelegations: ActiveDelegationState[]
  agentInputs: AgentInputItem[]
  autoContinuation: AutoContinuationInfo | null
}

const DEFAULT_PROMPT_CAPS: PromptCapabilitiesInfo = {
  image: false,
  audio: false,
  embedded_context: false,
}

export function denormalizeSnapshot(wire: LiveSessionSnapshot): SnapshotPatch {
  const toolMap = new Map<string, ToolCallState>()
  for (const tc of wire.active_tool_calls) {
    toolMap.set(tc.id, tc)
  }
  const activity = observeSessionActivity(wire.activity, true)
  const liveMessage = wire.live_message
    ? denormalizeLiveMessage(wire.live_message, toolMap)
    : null
  if (liveMessage && activity?.snapshot.started_at) {
    liveMessage.startedAt = liveTurnStartedAt(
      activity.snapshot,
      activity.receivedAt
    )
  }

  return {
    connectionId: wire.connection_id,
    activity,
    status: wire.status,
    sessionId: wire.external_id,
    modes: wire.modes,
    configOptions: wire.config_options,
    modelSwitchCapability: wire.model_switch_capability ?? "none",
    availableCommands: wire.available_commands ?? null,
    usage: wire.usage,
    compactionAtTokens:
      wire.compaction_at_tokens ?? wire.usage?.compaction_at_tokens ?? null,
    compactionPending:
      wire.compaction_pending === true ||
      wire.usage?.compaction_pending === true,
    liveMessage,
    pendingPermission: wire.pending_permission
      ? {
          request_id: wire.pending_permission.request_id,
          // Pass the raw forwarded tool_call through unchanged.
          // `parsePermissionToolCall` walks rawInput / content / locations /
          // patch / plan to render the approval dialog — synthesizing
          // `{ description }` here would force the user to approve blind
          // after a refresh.
          tool_call: wire.pending_permission.tool_call,
          options: wire.pending_permission.options,
          queued: wire.pending_permission.queued,
        }
      : null,
    // The snapshot shape already matches PendingQuestionState; pass through.
    pendingAskQuestion: wire.pending_question ?? null,
    interactiveHtml: wire.interactive_html ?? [],
    pendingChannelConfirmation: wire.pending_channel_confirmation ?? null,
    pendingUserMessage: wire.pending_user_message
      ? {
          messageId: wire.pending_user_message.message_id,
          blocks: wire.pending_user_message.blocks,
        }
      : null,
    promptCapabilities: wire.prompt_capabilities ?? DEFAULT_PROMPT_CAPS,
    selectorsReady: wire.selectors_ready,
    supportsFork: wire.fork_supported,
    configStale: wire.config_stale ?? false,
    configStaleKind: wire.config_stale_kind ?? null,
    backgroundOutstanding: wire.background_outstanding ?? 0,
    runtimeTaskActivity: wire.runtime_task_activity ?? null,
    backgroundUncertain: wire.background_uncertain ?? false,
    lastError: normalizeLastError(wire.last_error),
    lastErrorDetails: wire.last_error?.details?.trim()
      ? wire.last_error.details
      : null,
    sessionFailures: wire.session_failures ?? [],
    eventSeq: wire.event_seq,
    activeDelegations: wire.active_delegations ?? [],
    agentInputs: wire.agent_inputs ?? [],
    autoContinuation: wire.auto_continuation ?? null,
  }
}

function normalizeLastError(
  lastError: LiveSessionSnapshot["last_error"]
): string | null {
  const message =
    lastError && typeof lastError.message === "string"
      ? lastError.message.trim()
      : ""
  return message || null
}

function denormalizeLiveMessage(
  wire: WireLiveMessage,
  toolMap: Map<string, ToolCallState>
): LocalLiveMessage {
  const startedAtMs = Date.parse(wire.started_at)
  return {
    id: wire.id,
    role: wire.role === "tool" ? "tool" : "assistant",
    content: wire.content
      .map((block) => denormalizeBlock(block, toolMap))
      .filter((b): b is LocalLiveContentBlock => b !== null),
    startedAt: Number.isNaN(startedAtMs) ? Date.now() : startedAtMs,
    model: wire.model ?? null,
  }
}

function denormalizeBlock(
  wire: WireLiveContentBlock,
  toolMap: Map<string, ToolCallState>
): LocalLiveContentBlock | null {
  switch (wire.kind) {
    case "text":
      return { type: "text", text: wire.text }
    case "thinking":
      return { type: "thinking", text: wire.text }
    case "plan":
      // Wire `plan.entries` is `unknown` (passed through opaque from agent);
      // local shape expects PlanEntryInfo[]. We cast — backend's typed plan
      // payload is structurally identical to the local PlanEntryInfo[] shape
      // in practice (both are the agent's plan output forwarded verbatim).
      return { type: "plan", entries: wire.entries as never }
    case "user_input": {
      const createdAt = Date.parse(wire.created_at)
      return {
        type: "user_input",
        messageId: wire.message_id,
        blocks: wire.blocks,
        createdAt: Number.isNaN(createdAt) ? Date.now() : createdAt,
      }
    }
    case "tool_call_ref": {
      const tc = toolMap.get(wire.tool_call_id)
      if (!tc) {
        // Snapshot referenced a tool_call that wasn't in active_tool_calls.
        // Skip the block — the next tool_call event will recreate it.
        return null
      }
      return { type: "tool_call", info: toolStateToInfo(tc) }
    }
  }
}

function toolStateToInfo(tc: ToolCallState): ToolCallInfo {
  // Backend's structured output is collapsed into a single raw chunk for
  // hydration. Chunk history isn't recoverable from the snapshot — the
  // frontend's per-chunk delta tracking will resume from subsequent events.
  const outputChunks: string[] = []
  let outputBytes = 0
  if (tc.output) {
    const nativeOutput = Object.prototype.hasOwnProperty.call(
      tc.meta?.iyw ?? {},
      "rawOutputAppend"
    )
    const serialized =
      typeof tc.output === "string"
        ? tc.output
        : nativeOutput && tc.output.kind === "text"
          ? tc.output.content
          : JSON.stringify(tc.output)
    outputChunks.push(serialized)
    outputBytes = serialized.length
  }
  return {
    tool_call_id: tc.id,
    title: tc.label,
    kind: tc.kind,
    status: tc.status,
    content: tc.content,
    raw_input: tc.input == null ? null : JSON.stringify(tc.input),
    raw_output_chunks: outputChunks,
    raw_output_total_bytes: outputBytes,
    locations: tc.locations ?? null,
    meta: tc.meta ?? null,
    images: tc.images ?? [],
  }
}
