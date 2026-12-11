import { create } from "zustand"
import {
  advanceConsumptionEpoch,
  consumptionEpoch,
  clearSessionConsumption,
} from "./conversation-consumption"
import type {
  LiveMessage,
  ToolCallInfo,
} from "@/contexts/acp-connections-context"
import { getFolderConversation } from "@/lib/api"
import {
  mergeEarlierConversationHistory,
  mergeRefreshedConversationHistory,
} from "@/lib/conversation-history-merge"
import { getTransport } from "@/lib/transport"
import {
  metadataRefreshDelay,
  USAGE_RETRY_DELAYS_MS,
} from "@/lib/conversation-usage-retry"
import { registerBackendScopedStoreReset } from "@/stores/backend-scoped-store-reset"
import type {
  AgentExecutionStats,
  DbConversationDetail,
  MessageTurn,
  PlanEntryInfo,
  SessionStats,
  ToolCallStatus,
  TurnUsage,
} from "@/lib/types"
import {
  inferLiveToolName,
  parseGoalUpdateTitle,
} from "@/lib/tool-call-normalization"
import { COLLAB_AGENT_TOOL_NAME, mergeCollabOp } from "@/lib/collab-tool"
import { collapseLiveCollabBlocks } from "@/lib/collab-collapse"
import { kimiTodoWriteEntries } from "@/lib/plan-parse"
import { toErrorMessage } from "@/lib/app-error"
import { parseDisplayImageMetadata } from "@/lib/display-image-metadata"
import {
  extractDeliveredImage,
  isImageGenerationToolName,
} from "@/lib/image-delivery"
import {
  computeTurnMetadataPatches,
  resolveForkMessageId,
} from "@/stores/turn-metadata"
import { completeTurnTiming } from "@/lib/turn-duration"
import {
  mergeTurnCompletions,
  recordTurnCompletion,
  type TurnCompletionRecord,
} from "@/lib/turn-completion"
import {
  measuredTurnTimings,
  rememberTurnTimings,
} from "@/lib/turn-performance"
import {
  BACKGROUND_TASK_MARKER,
  settleLiveBackgroundTask,
} from "@/lib/background-agent"
import { parseFeedbackCheckOutcome } from "@/lib/feedback-check"
import {
  rememberStreamingTail,
  reuseStreamingTail,
} from "./streaming-tail-cache"

export { computeTurnMetadataPatches } from "@/stores/turn-metadata"

/**
 * Conversation-runtime shared state as a Zustand store — the per-conversation
 * session map (DB detail, optimistic/local/streaming turns, live message, sync
 * state) plus the reducer that drives it.
 *
 * Migrated from a React `useReducer` context whose single merged value flipped
 * on every ~16ms streaming token, re-rendering every consumer. The reducer and
 * all pure timeline-building helpers below are preserved verbatim; only the
 * React wiring (context value, per-render callbacks) is replaced. Components
 * subscribe to the narrowest slice — their own session
 * (`byConversationId.get(id)`) or derived timeline (`selectTimelineTurns`) — so
 * an unrelated conversation's stream no longer re-renders them; callbacks read
 * fresh state via `useConversationRuntimeStore.getState()`.
 *
 * The thin `ConversationRuntimeProvider` / `useConversationRuntime()` shim in
 * `contexts/conversation-runtime-context.tsx` re-exports this module for
 * backwards compatibility.
 */
export type ConversationSyncState = "idle" | "awaiting_persist"

export type ConversationTimelinePhase = "persisted" | "optimistic" | "streaming"

export interface ConversationTimelineTurn {
  key: string
  turn: MessageTurn
  phase: ConversationTimelinePhase
  pendingInput?: boolean
  // Tool call IDs whose results are still streaming (only set for streaming-phase items).
  // The adapter uses this to keep the tool in "running" state while exposing partial output.
  inProgressToolCallIds?: Set<string>
}

export interface BackgroundOverlayEntry {
  turn: MessageTurn
  watermark: number
}

export interface PendingBackgroundSettlement {
  toolUseId: string
  taskId: string
  status: string
  summary: string | null
  result: string | null
}

export const BACKGROUND_OVERLAY_HARD_CAP = 300

export interface ConversationRuntimeSession {
  conversationId: number
  externalId: string | null
  dbConversationId: number | null

  // DB data (cold open only)
  detail: DbConversationDetail | null
  detailLoading: boolean
  detailError: string | null

  // ACP `session/load` failed in a non-recoverable way (currently only when
  // the agent reports ResourceNotFound for the historical session_id). Set
  // by the connections layer via setAcpLoadError; cleared by the user
  // pressing Reload, by a successful detail refetch, or when a new ACP
  // session takes over.
  acpLoadError: string | null

  // Active session accumulated turns (promoted optimistic + completed streaming)
  localTurns: MessageTurn[]
  turnCompletions: TurnCompletionRecord[]
  backgroundTurns: BackgroundOverlayEntry[]
  pendingBackgroundSettlements: PendingBackgroundSettlement[]

  // Temporary state
  optimisticTurns: MessageTurn[]
  liveMessage: LiveMessage | null

  // Sync
  syncState: ConversationSyncState
  activeTurnToken: string | null

  // Read-only delegation-child viewer marker. When true, `getTimelineTurns`
  // suppresses the persisted copy of the (single) reply turn while this
  // session has a live or just-promoted reply — so the sub-agent dialog shows
  // the kickoff + live/local reply exactly once, never a persisted partial
  // beside the live stream. Off for normal panels (which never set it), so
  // their multi-turn history is untouched. See `getTimelineTurns`.
  liveOwnsActiveTurn: boolean

  // Known kickoff prompt text for a delegation-child viewer (the parent's
  // `delegate_to_agent` task, available synchronously in the card). While
  // `liveOwnsActiveTurn` is set and the persisted transcript has not yet
  // surfaced the child's user turn (the agent CLI writes its JSONL
  // asynchronously, so the DB read lags the stream by up to seconds),
  // `getTimelineTurns` synthesizes the kickoff user turn from this so it
  // shows immediately above the streaming reply instead of after the child
  // finishes. Cleared automatically once the real persisted user turn lands.
  delegationKickoffText: string | null

  // Session-level stats (token usage, context window, etc.)
  sessionStats: SessionStats | null

  // Assistant turns already persisted before the current local batch began.
  // Captured at send time so mid-stream detail refreshes cannot move it.
  historyAssistantBaseline: number | null

  // Cleanup
  pendingCleanup: boolean
}

interface ConversationRuntimeState {
  byConversationId: Map<number, ConversationRuntimeSession>
  conversationIdByExternalId: Map<string, number>
}

const initialState: ConversationRuntimeState = {
  byConversationId: new Map(),
  conversationIdByExternalId: new Map(),
}

// Shared stable reference for the "no session" timeline result, so callers
// memoizing on the returned array (MessageListView's `threadItems`) don't see
// a fresh array on every render for conversations that don't exist yet.
const EMPTY_TIMELINE: ConversationTimelineTurn[] = []

type Action =
  | {
      type: "FETCH_DETAIL_START"
      conversationId: number
    }
  | {
      type: "FETCH_DETAIL_SUCCESS"
      conversationId: number
      detail: DbConversationDetail
      /**
       * Keep `liveMessage` / `optimisticTurns` / `localTurns` across this
       * detail load even though `syncState` isn't "awaiting_persist". The
       * sub-agent dialog sets this for a fetch issued while the child is
       * mid-stream: it loads the persisted detail to surface the user kickoff
       * turn, but the bridged/promoted reply must survive the fetch (otherwise
       * the streamed turn would blank until the next ContentDelta re-bridges
       * it, and a late-resolving partial could momentarily replace it).
       */
      preserveLive?: boolean
    }
  | {
      type: "SET_LIVE_OWNS_ACTIVE_TURN"
      conversationId: number
      value: boolean
      /**
       * Optional kickoff prompt text to store alongside the flag. `undefined`
       * leaves the existing `delegationKickoffText` untouched (e.g. a pure
       * clear); a string (or null) overwrites it. The sub-agent dialog passes
       * the parent's known `delegate_to_agent` task so the kickoff user turn
       * can be synthesized before the async transcript catches up.
       */
      kickoffText?: string | null
    }
  | {
      type: "FETCH_DETAIL_ERROR"
      conversationId: number
      error: string
    }
  | {
      type: "PREPEND_HISTORY_SUCCESS"
      conversationId: number
      detail: DbConversationDetail
    }
  | {
      type: "COMPLETE_TURN"
      conversationId: number
      /**
       * Optional authoritative liveMessage from the caller. `session.liveMessage`
       * is kept current by the connection dispatch's liveMessage sink (writes
       * synchronously as each batch is applied — see `registerLiveMessageSink`),
       * so the fallback already holds the final chunk. The conversation panel
       * therefore omits it (it no longer subscribes to conn.liveMessage) and
       * relies on the sink-synced value; the sub-agent dialog's own child bridge
       * still passes it explicitly. When provided, it is preferred.
       */
      liveMessage?: LiveMessage | null
    }
  | {
      type: "APPLY_BACKGROUND_ACTIVITY"
      conversationId: number
      turns: MessageTurn[]
      watermark: number
    }
  | {
      type: "RESOLVE_BACKGROUND_TASK"
      conversationId: number
      settlement: PendingBackgroundSettlement
    }
  | {
      type: "APPEND_OPTIMISTIC_TURN"
      conversationId: number
      turn: MessageTurn
      turnToken: string
    }
  | {
      // Roll back an optimistic user turn that never reached the backend
      // (e.g. the send was rejected because a turn was already in flight, and
      // the draft is being re-queued instead). Resets syncState to idle when no
      // other optimistic turns remain so a stranded `awaiting_persist` doesn't
      // block the next detail reconciliation.
      type: "REMOVE_OPTIMISTIC_TURN"
      conversationId: number
      id: string
    }
  | {
      // Cross-client VIEWER synthesizes the sender's user turn from a
      // `user_message` event / snapshot. Idempotent + sender-guarded in the
      // reducer (never fires on a client that has its own in-flight send).
      type: "APPEND_VIEWER_USER_TURN"
      conversationId: number
      turn: MessageTurn
    }
  | {
      type: "SET_LIVE_MESSAGE"
      conversationId: number
      liveMessage: LiveMessage | null
      /**
       * When true, bypass the stale-reconnect-replay guard. The caller has
       * verified that the source connection is currently producing this
       * liveMessage (e.g. status === "prompting"), so the content is fresh
       * rather than a post-completion replay. Required for the rekey path
       * (close+reopen mid-turn): the runtime session for the persisted
       * conversation id is brand-new, has no liveMessage, and may already
       * see the user turn in `detail.turns` once cold-load resolves —
       * which would otherwise trigger the guard and drop the live
       * assistant content.
       */
      isLive?: boolean
    }
  | {
      type: "SET_EXTERNAL_ID"
      conversationId: number
      externalId: string | null
    }
  | {
      type: "SET_DB_CONVERSATION_ID"
      conversationId: number
      dbConversationId: number | null
    }
  | {
      type: "SET_SYNC_STATE"
      conversationId: number
      syncState: ConversationSyncState
    }
  | {
      type: "MIGRATE_CONVERSATION"
      fromConversationId: number
      toConversationId: number
    }
  | {
      type: "SET_PENDING_CLEANUP"
      conversationId: number
      pendingCleanup: boolean
    }
  | {
      type: "PATCH_TURN_METADATA"
      conversationId: number
      turnPatches: Array<{
        index: number
        fork_message_id?: string | null
        usage?: TurnUsage | null
        duration_ms?: number | null
        model?: string | null
        completed_at?: string | null
      }>
      sessionStats?: SessionStats | null
    }
  | {
      type: "SET_ACP_LOAD_ERROR"
      conversationId: number
      error: string | null
    }
  | { type: "EVICT_CONVERSATION_CONTENT"; conversationId: number }
  | { type: "REMOVE_CONVERSATION"; conversationId: number }
  | { type: "RESET" }

function createEmptySession(
  conversationId: number
): ConversationRuntimeSession {
  return {
    conversationId,
    externalId: null,
    dbConversationId: null,
    detail: null,
    detailLoading: false,
    detailError: null,
    acpLoadError: null,
    localTurns: [],
    turnCompletions: [],
    backgroundTurns: [],
    pendingBackgroundSettlements: [],
    optimisticTurns: [],
    liveMessage: null,
    syncState: "idle",
    activeTurnToken: null,
    liveOwnsActiveTurn: false,
    delegationKickoffText: null,
    sessionStats: null,
    historyAssistantBaseline: null,
    pendingCleanup: false,
  }
}

function batchStartHistoryBaseline(
  current: ConversationRuntimeSession,
  promptId: string
): number | null {
  if (current.localTurns.length > 0 || current.optimisticTurns.length > 0) {
    return current.historyAssistantBaseline
  }
  const turns = current.detail?.turns ?? []
  const inFlightId = current.detail?.in_flight_user_turn_id ?? null
  const cutoff =
    inFlightId === promptId
      ? turns.findIndex((turn) => turn.role === "user" && turn.id === promptId)
      : -1
  const history = cutoff === -1 ? turns : turns.slice(0, cutoff + 1)
  return (
    (current.detail?.history_assistant_turns_before ?? 0) +
    history.filter((turn) => turn.role === "assistant").length
  )
}

interface BuiltStreamingTurns {
  turns: MessageTurn[]
  inProgressToolCallIds: Set<string>
}

interface StreamingTurnGroup {
  role: "assistant" | "user"
  blocks: MessageTurn["blocks"]
  id?: string
  timestamp?: string
}

// Cache joined chunk output keyed by chunks-array identity. The ACP reducer
// creates a new chunks array only when streaming output actually changes, so
// a WeakMap keyed on the array reference lets repeated renders reuse the
// joined string without re-running O(n) concatenation.
const joinedOutputCache = new WeakMap<readonly string[], string>()
const streamingTurnsCache = new WeakMap<
  LiveMessage,
  Map<number, BuiltStreamingTurns>
>()

function getJoinedChunks(chunks: readonly string[]): string {
  if (chunks.length === 0) return ""
  if (chunks.length === 1) return chunks[0]
  const cached = joinedOutputCache.get(chunks)
  if (cached !== undefined) return cached
  const joined = chunks.join("")
  joinedOutputCache.set(chunks, joined)
  return joined
}

/**
 * Clean raw Agent tool output that may be JSON or XML wrapped.
 *
 * Streaming Agent results often arrive as raw JSON (e.g. content block
 * arrays from Claude Code, or status wrappers from Codex) or with
 * `<task_result>` XML tags (OpenCode). This function extracts the human-
 * readable text so the Agent card displays clean output.
 */
function cleanAgentOutput(output: string | null): string | null {
  if (!output) return null
  let text = output.trim()
  if (!text) return null

  // Step 1: Unwrap JSON containers (no recursion — single-level unwrap)
  // JSON array of content blocks: [{"type":"text","text":"..."},...]
  if (text.startsWith("[")) {
    try {
      const arr = JSON.parse(text)
      if (Array.isArray(arr)) {
        const texts: string[] = []
        for (const item of arr) {
          if (
            item &&
            typeof item === "object" &&
            typeof item.text === "string"
          ) {
            texts.push(item.text)
          }
        }
        if (texts.length > 0) text = texts.join("\n")
      }
    } catch {
      /* not valid JSON */
    }
  } else if (text.startsWith("{")) {
    // JSON object with common result fields
    try {
      const obj = JSON.parse(text) as Record<string, unknown>
      for (const key of ["result", "output", "text", "content", "completed"]) {
        if (typeof obj[key] === "string") {
          text = (obj[key] as string).trim()
          break
        }
      }
    } catch {
      /* not valid JSON */
    }
  }

  // Step 2: Strip leading session / task_id lines that some agents prepend
  // before the actual result (e.g. "task_id: ses_xxx (for resuming ...)").
  text = text.replace(/^task_id:\s*\S+[^\n]*\n+/, "").trim()
  if (!text) return null

  // Step 3: Extract from <task_result> XML wrapper (OpenCode)
  const tagStart = text.indexOf("<task_result>")
  if (tagStart !== -1) {
    const contentStart = tagStart + "<task_result>".length
    const contentEnd = text.indexOf("</task_result>", contentStart)
    const extracted = text
      .substring(contentStart, contentEnd === -1 ? undefined : contentEnd)
      .trim()
    if (extracted) return extracted
  }

  return text
}

/**
 * Decide whether a live `ToolCallInfo` is codex-acp's image-generation
 * tool call. Detection has to fire during the in-flight window
 * (ImageGenerationBegin, no images yet) so we can't rely on `images.length`
 * alone — the load-bearing signal during that window is the title.
 *
 * Layered detection:
 *   1. `title === "Image generation"` — codex-acp PR #271 hardcodes this
 *      exact English string in `start_image_generation` and
 *      `end_image_generation`. Primary path.
 *   2. Case-insensitive title match — defensive for any future codex-acp
 *      casing/whitespace drift.
 *   3. Built-in `generate_iyw_image` tool identity — the IYW gateway emits
 *      an ordinary MCP ToolCall, so the name is the only signal before output.
 *   4. `images.length > 0` — defensive when title is somehow lost but
 *      images are present (e.g. a snapshot replay that drops the title).
 *
 * The function is intentionally NOT a generic `kind === "other"` matcher
 * because many tools surface as ToolKind::Other.
 */
function isImageGenerationToolCall(
  info: {
    title?: string | null
    images?: { length: number } | null
  },
  toolName: string
): boolean {
  if (isImageGenerationToolName(toolName)) return true
  const title = (info.title ?? "").trim()
  if (title === "Image generation") return true
  if (title.toLowerCase() === "image generation") return true
  if (/(?:^|[^a-z0-9])generate_iyw_image(?:$|[^a-z0-9])/i.test(title)) {
    return true
  }
  return (info.images?.length ?? 0) > 0
}

/**
 * Narrow the wire-typed `ToolCallInfo.status` (declared as `string`) into
 * the strict `ToolCallStatus` union — the reducer only ever stores wire
 * values, but the type system doesn't see that. Anything else falls back
 * to `null` and the renderer treats it as in-flight.
 */
function narrowToolCallStatus(status: string): ToolCallStatus | null {
  switch (status) {
    case "pending":
    case "in_progress":
    case "completed":
    case "failed":
      return status
    default:
      return null
  }
}

/**
 * Strip codex-acp's `"Revised prompt: <text>"` framing from a live
 * `ToolCallInfo.content` string and return the inner text. codex-acp PR #271
 * wraps the codex `revised_prompt` field this way before serialising it as
 * `ToolCallContent::Text` (see `image_generation_content` in codex-acp). The
 * prefix is hardcoded English in upstream, so we match it literally.
 *
 * Returns `null` when content is missing, empty after trimming, or doesn't
 * carry a recognisable revised-prompt frame.
 */
function extractRevisedPrompt(content: string | null): string | null {
  if (!content) return null
  const trimmed = content.trim()
  if (trimmed.length === 0) return null
  const PREFIX = "Revised prompt:"
  if (trimmed.startsWith(PREFIX)) {
    const rest = trimmed.slice(PREFIX.length).trim()
    return rest.length > 0 ? rest : null
  }
  // Fall back to the raw content for unforeseen wrappers (e.g. localized
  // frames in future codex-acp versions). Better to surface something to the
  // user than silently drop it.
  return trimmed
}

/** First filesystem path from an ACP tool call's `locations` (`[{ path }]`), or null. */
function firstLocationPath(locations: unknown): string | null {
  if (!Array.isArray(locations)) return null
  for (const loc of locations) {
    if (loc && typeof loc === "object") {
      const p = (loc as { path?: unknown }).path
      if (typeof p === "string" && p.length > 0) return p
    }
  }
  return null
}

function resolveLiveToolInput(
  toolName: string,
  info: ToolCallInfo
): string | null {
  // codex collab tool calls drop the ACP `title` (the op: spawnAgent/wait/
  // closeAgent/…) downstream — only `meta` is forwarded. Merge it back into the
  // rawInput so the card can render an op-aware title. Live-only path; falls
  // through to the raw input when there's no op or it isn't a JSON object.
  if (toolName === COLLAB_AGENT_TOOL_NAME && info.raw_input) {
    const merged = mergeCollabOp(info.raw_input, info.title)
    if (merged) return merged
  }

  if (info.raw_input && info.raw_input.trim().length > 0) {
    return info.raw_input
  }

  // codex classifies file-reading shell commands (sed/cat/head) as ACP `read`
  // commandActions: kind="read", the path only in `locations`/`title`, and NO
  // raw_input (codex-acp createCommandActionEvent). Synthesize a `file_path` from
  // the location so the read card derives a "Read <path>" title + file view,
  // matching a normal read instead of falling back to "read: <output>".
  if (toolName === "read") {
    const path = firstLocationPath(info.locations)
    if (path) return JSON.stringify({ file_path: path })
  }

  const goal = parseGoalUpdateTitle(info.title)
  if (!goal) return info.raw_input

  if (toolName === "create_goal") {
    return JSON.stringify({ objective: goal.objective })
  }
  if (toolName === "update_goal") {
    return JSON.stringify({
      status: goal.status,
      objective: goal.objective,
    })
  }

  return info.raw_input
}

function liveUserInputText(
  block: LiveMessage["content"][number]
): string | null {
  if (block.type !== "user_input") return null
  const text = block.blocks
    .filter((item) => item.type === "text")
    .map((item) => item.text.trim())
    .filter(Boolean)
    .join("\n")
  return text || null
}

function feedbackToolOutput(info: ToolCallInfo): string | null {
  if (info.raw_output_chunks.length > 0) {
    return getJoinedChunks(info.raw_output_chunks)
  }
  return info.content
}

function hiddenLiveFeedbackToolIds(
  content: LiveMessage["content"],
  getToolName: (info: ToolCallInfo) => string
): Set<string> {
  const userTexts = content.map(liveUserInputText)
  const claimed = new Set<number>()
  const hidden = new Set<string>()
  for (const block of content) {
    if (block.type !== "tool_call") continue
    if (getToolName(block.info) !== "check_user_feedback") continue
    if (block.info.status !== "completed") continue
    const entries = parseFeedbackCheckOutcome(
      feedbackToolOutput(block.info)
    )?.entries
    if (!entries?.length) continue
    const matches: number[] = []
    const pending = new Set<number>()
    for (const entry of entries) {
      const match = userTexts.findIndex(
        (text, index) =>
          !claimed.has(index) &&
          !pending.has(index) &&
          text === entry.text.trim()
      )
      if (match < 0) break
      matches.push(match)
      pending.add(match)
    }
    if (matches.length !== entries.length) continue
    matches.forEach((index) => claimed.add(index))
    hidden.add(block.info.tool_call_id)
  }
  return hidden
}

export function buildStreamingTurnsFromLiveMessage(
  conversationId: number,
  liveMessage: LiveMessage
): BuiltStreamingTurns {
  const cachedByConversation = streamingTurnsCache.get(liveMessage)
  const cached = cachedByConversation?.get(conversationId)
  if (cached) return cached
  const incremental = reuseStreamingTail(conversationId, liveMessage)
  if (incremental) {
    streamingTurnsCache.set(
      liveMessage,
      new Map([[conversationId, incremental]])
    )
    return incremental
  }
  // Consolidate codex collab capsules first (spawn execution + per-wait result,
  // close folded in) so live matches the history reconstruction. No-op when the
  // message has no collab tool calls. See collab-collapse.ts.
  const content = collapseLiveCollabBlocks(liveMessage.content)

  // Kimi Code live TodoList handling. Kimi emits BOTH a `TodoList` tool_call AND
  // a canonical `plan` update for each write; the reducer collapses all plan
  // updates into a single latest `plan` block. `hasLivePlan` gates the one-frame
  // pre-plan fallback in the tool_call case. `latestKimiTodoEntries` is the
  // canonical plan content: the LAST Kimi write's todos, which are always as
  // fresh as — and, in the one-event window before that write's own `plan`
  // update lands, fresher than — the (collapsed) plan block. Rendering the plan
  // block from these avoids showing the previous write's stale plan during that
  // window. Null for non-Kimi sessions (e.g. Claude Code), where the synthetic
  // plan block is the sole source and is used verbatim.
  const hasLivePlan = content.some((block) => block.type === "plan")
  let latestKimiTodoEntries: PlanEntryInfo[] | null = null
  for (const block of content) {
    if (block.type === "tool_call") {
      const entries = kimiTodoWriteEntries(block.info.raw_input)
      if (entries) latestKimiTodoEntries = entries
    }
  }

  // ── Phase 1: Identify agent → child relationships ──────────────────
  // Uses meta.claudeCode.parentToolUseId when available (precise), with
  // position-based fallback for agents that don't provide it.
  const agentChildren = new Map<
    string,
    Array<{ info: ToolCallInfo; toolName: string }>
  >()
  const childToolCallIds = new Set<string>()

  // Cache inferred tool names — inferLiveToolName is called per tool_call
  // in both Phase 1 and Phase 2; caching avoids redundant computation.
  const inferredNames = new Map<string, string>()
  const getToolName = (info: ToolCallInfo): string => {
    const cached = inferredNames.get(info.tool_call_id)
    if (cached !== undefined) return cached
    const name = inferLiveToolName({
      title: info.title,
      kind: info.kind,
      rawInput: info.raw_input,
      meta: info.meta,
    })
    inferredNames.set(info.tool_call_id, name)
    return name
  }
  const hiddenFeedbackToolIds = hiddenLiveFeedbackToolIds(content, getToolName)

  // First pass: register all agent tool_call IDs
  const agentIds = new Set<string>()
  for (const block of content) {
    if (block.type !== "tool_call") continue
    if (getToolName(block.info) === "agent") {
      agentIds.add(block.info.tool_call_id)
      agentChildren.set(block.info.tool_call_id, [])
    }
  }

  // Second pass: assign children using parentToolUseId or position fallback.
  // Positional fallback only captures while the agent is still in-progress;
  // once it completes/fails, subsequent tool calls are treated as top-level.
  let positionalAgentId: string | null = null

  for (const block of content) {
    if (block.type === "tool_call") {
      const toolName = getToolName(block.info)

      if (toolName === "agent") {
        const isFinal =
          block.info.status === "completed" || block.info.status === "failed"
        // Only capture children while the agent is still running
        positionalAgentId = isFinal ? null : block.info.tool_call_id
      } else {
        // Extract the parent tool-call id from ACP meta. Both Claude Code and
        // CodeBuddy link a native sub-agent's child tool calls to the parent
        // Agent tool call this way — just under different keys:
        //   - Claude Code: nested `meta.claudeCode.parentToolUseId`
        //   - CodeBuddy:   flat  `meta["codebuddy.ai/parentToolCallId"]`
        // Reading both makes CodeBuddy sub-agents nest precisely (like Claude
        // Code) instead of falling back to the positional heuristic, which the
        // sub-agent's interleaved thinking blocks break. Guard each access level
        // to avoid crashes on unexpected shapes from other agents.
        const meta = block.info.meta
        let parentId: string | undefined
        if (meta && typeof meta === "object") {
          if ("claudeCode" in meta) {
            const cc = (meta as Record<string, unknown>).claudeCode
            if (cc && typeof cc === "object" && "parentToolUseId" in cc) {
              const pid = (cc as Record<string, unknown>).parentToolUseId
              if (typeof pid === "string") parentId = pid
            }
          }
          if (!parentId) {
            const cbParent = (meta as Record<string, unknown>)[
              "codebuddy.ai/parentToolCallId"
            ]
            if (typeof cbParent === "string") parentId = cbParent
          }
        }

        // Use explicit parent id when available, positional fallback only for
        // in-progress agents.
        const resolvedParent =
          parentId && agentIds.has(parentId) ? parentId : positionalAgentId

        if (resolvedParent) {
          childToolCallIds.add(block.info.tool_call_id)
          agentChildren
            .get(resolvedParent)
            ?.push({ info: block.info, toolName })
        }
      }
    } else if (positionalAgentId) {
      // A non-tool block (text/thinking/plan) means the main agent is
      // producing new content — stop position-based capture.
      positionalAgentId = null
    }
  }

  // ── Phase 2: Build turns, nesting children inside Agent results ────
  // Split streaming content into multiple turns matching the historical
  // pattern: each "round" (text/thinking + tool calls + tool results) is a
  // separate turn. A new turn starts when a text/thinking/plan block appears
  // after completed tool calls in the current group.
  const groups: StreamingTurnGroup[] = [{ role: "assistant", blocks: [] }]
  let currentGroupHasCompletedTool = false
  const inProgressToolCallIds = new Set<string>()

  for (const block of content) {
    const isContentBlock =
      block.type === "text" ||
      block.type === "thinking" ||
      block.type === "plan"

    if (isContentBlock && currentGroupHasCompletedTool) {
      groups.push({ role: "assistant", blocks: [] })
      currentGroupHasCompletedTool = false
    }

    const currentBlocks = groups[groups.length - 1].blocks

    switch (block.type) {
      case "text":
        if (block.text.length > 0) {
          currentBlocks.push({ type: "text", text: block.text })
        }
        break
      case "thinking":
        // Keep empty thinking blocks during streaming so the reasoning UI
        // can show its "Thinking..." indicator before any reasoning text
        // arrives (and for newer Claude models that redact reasoning text
        // entirely while still emitting thinking blocks).
        currentBlocks.push({ type: "thinking", text: block.text })
        break
      case "plan": {
        // Carry the live plan through as a first-class `plan` block so it
        // renders in a dedicated <PlanCard> instead of being down-converted
        // into a `thinking`/reasoning block. For a Kimi Code session, prefer the
        // latest TodoList write's todos over this (possibly one-event-stale)
        // collapsed plan, so a new write's content shows immediately rather than
        // the previous write's until Kimi's own `plan` update catches up.
        currentBlocks.push({
          type: "plan",
          entries: latestKimiTodoEntries ?? block.entries,
        })
        break
      }
      case "user_input":
        groups.push({
          role: "user",
          blocks: block.blocks,
          id: block.messageId,
          timestamp: new Date(block.createdAt).toISOString(),
        })
        groups.push({ role: "assistant", blocks: [] })
        currentGroupHasCompletedTool = false
        break
      case "tool_call": {
        if (hiddenFeedbackToolIds.has(block.info.tool_call_id)) break
        // Skip child tool calls — they are nested inside Agent cards
        if (childToolCallIds.has(block.info.tool_call_id)) break
        const toolName = getToolName(block.info)

        // ACP adapters may expose MCP results either as content text or as
        // SDK raw_output. Keep image recognition aligned with the generic tool
        // result card so Codex's `{ error, result }` envelope is not missed.
        const rawOutput =
          block.info.raw_output_chunks.length > 0
            ? getJoinedChunks(block.info.raw_output_chunks)
            : null
        const resolvedOutput = rawOutput ?? block.info.content
        const displayedImage =
          parseDisplayImageMetadata(rawOutput) ??
          parseDisplayImageMetadata(block.info.content)
        if (displayedImage) {
          currentBlocks.push({
            type: "display_image",
            caption: displayedImage.caption,
            name: displayedImage.name,
            source_kind: displayedImage.sourceKind,
            image: {
              data: "",
              mime_type: displayedImage.mimeType,
              uri: displayedImage.uri,
            },
          })
          if (
            block.info.status === "completed" ||
            block.info.status === "failed"
          ) {
            currentGroupHasCompletedTool = true
          }
          break
        }

        // codex-acp v0.14+ image generation surfaces as a `ToolCall` whose
        // ACP-wire shape is `(title="Image generation", kind=Other,
        // content=[Text("Revised prompt: ..."), Image{...}])`. Render this
        // as a dedicated `image_generation` block instead of the generic
        // tool_use + tool_result pair so:
        //   - live and historical (JSONL) paths converge on the same
        //     ContentBlock variant (zero asymmetry)
        //   - the user sees one labeled "Image generation" card instead of
        //     a generic tool card sitting above a detached image
        //   - the new card is not folded into `groupConsecutiveToolCalls`
        //     (which only consumes `tool-call` parts)
        if (isImageGenerationToolCall(block.info, toolName)) {
          // codex-acp emits one image per ToolCall (each `call_id` is a
          // single ImageGenerationBegin/End pair). One block per image —
          // multiple images in a turn become multiple consecutive blocks.
          // Defensive fallback: if a future agent ever sends multiple
          // images in one ToolCall, we still emit one block per image so
          // each renders as its own card.
          const imgs = block.info.images ?? []
          const deliveredImage = isImageGenerationToolName(toolName)
            ? extractDeliveredImage(resolvedOutput)
            : null
          const revisedPrompt = deliveredImage
            ? null
            : extractRevisedPrompt(block.info.content)
          // Live ToolCallStatus is forwarded so the renderer can show a
          // failure slot when codex reports the call failed before any
          // image bytes arrived. Without this the in-flight skeleton would
          // sit there until TurnComplete clears `active_tool_calls`.
          const status = narrowToolCallStatus(block.info.status)
          const toolOutput =
            isImageGenerationToolName(toolName) &&
            (status === "completed" || status === "failed")
              ? resolvedOutput
              : null
          if (imgs.length === 0) {
            // In-flight placeholder: title arrived, image hasn't (or the
            // call failed without producing one).
            currentBlocks.push({
              type: "image_generation",
              revised_prompt: revisedPrompt,
              image: deliveredImage
                ? {
                    data: "",
                    mime_type: deliveredImage.mimeType,
                    uri: deliveredImage.uri,
                  }
                : null,
              status,
              tool_name: toolName,
              tool_output: toolOutput,
            })
          } else {
            for (const img of imgs) {
              const deliveredFallback =
                deliveredImage && !img.data && !img.uri ? deliveredImage : null
              currentBlocks.push({
                type: "image_generation",
                revised_prompt: revisedPrompt,
                image: deliveredFallback
                  ? {
                      data: "",
                      mime_type: deliveredFallback.mimeType,
                      uri: deliveredFallback.uri,
                    }
                  : {
                      data: img.data,
                      mime_type: img.mime_type,
                      uri: img.uri ?? null,
                    },
                status,
                tool_name: toolName,
                tool_output: toolOutput,
              })
            }
          }
          if (status === "completed" || status === "failed") {
            currentGroupHasCompletedTool = true
          }
          break
        }

        // Kimi Code emits BOTH a `TodoList` tool_call AND a canonical `plan`
        // update for the same write (claude-code-acp instead replaces the
        // tool_call with the plan). Render exactly one <PlanCard> with no
        // duplicate-card flash: once Kimi's own `plan` block is in this live
        // message, drop the redundant tool card (the synthetic plan renders it);
        // in the one-frame window before that plan block arrives (the tool_call
        // is processed one event earlier), render the plan from the call's own
        // todos so a PlanCard — never a generic tool card — shows immediately and
        // continues seamlessly (identical entries) when the synthetic block takes
        // over. Fail-safe: if Kimi never emitted the plan, the converted plan
        // still shows (no data loss). Identity is the exact Kimi todo-write input
        // shape because the real tool name "TodoList" is never on the live wire.
        const kimiTodos = kimiTodoWriteEntries(block.info.raw_input)
        if (kimiTodos) {
          if (!hasLivePlan) {
            currentBlocks.push({ type: "plan", entries: kimiTodos })
          }
          // `break` precedes the tool_use and tool_result pushes — no orphan
          // tool-result and no generic tool card for the suppressed write.
          break
        }

        currentBlocks.push({
          type: "tool_use",
          tool_use_id: block.info.tool_call_id,
          tool_name: toolName,
          input_preview: resolveLiveToolInput(toolName, block.info),
          // Forward the ACP `meta` field downstream so the renderer can
          // read delegation state (`meta["iyw-claw.delegation"]`) for
          // pre-binding / post-refresh fallback rendering of
          // <DelegatedSubThread>. Opaque pass-through — adapter layer
          // does not interpret.
          meta: block.info.meta,
        })
        const isFinalState =
          block.info.status === "completed" || block.info.status === "failed"
        // For agent tool calls, build agent_stats from collected children
        const isAgent = toolName === "agent"
        const children = isAgent
          ? (agentChildren.get(block.info.tool_call_id) ?? [])
          : []

        const agentStats: AgentExecutionStats | undefined =
          isAgent && children.length > 0
            ? {
                tool_calls: children.map(({ info: ci, toolName: cn }) => {
                  const cFinal =
                    ci.status === "completed" || ci.status === "failed"
                  const cOutput =
                    ci.raw_output_chunks.length > 0
                      ? getJoinedChunks(ci.raw_output_chunks)
                      : ci.content
                  return {
                    tool_name: cn,
                    input_preview: ci.raw_input?.substring(0, 500) ?? null,
                    output_preview: cFinal
                      ? (cOutput?.substring(0, 500) ?? null)
                      : null,
                    is_error: ci.status === "failed",
                  }
                }),
              }
            : undefined

        if (isFinalState) {
          currentBlocks.push({
            type: "tool_result",
            tool_use_id: block.info.tool_call_id,
            output_preview: isAgent
              ? cleanAgentOutput(resolvedOutput)
              : resolvedOutput,
            is_error: block.info.status === "failed",
            ...(agentStats ? { agent_stats: agentStats } : {}),
          })
          currentGroupHasCompletedTool = true
        } else if (resolvedOutput || (isAgent && children.length > 0)) {
          // In-progress tool that already produced partial output (or an
          // agent with child calls). Emit the running result so the renderer
          // can display live output / nested tool calls, and flag the
          // tool_call so the adapter keeps state="input-available".
          //
          // For Agents specifically, partial `content` from Claude Code's
          // Task tool echoes the prompt (and subagent message fragments)
          // before the real result arrives — suppress it so the Agent card
          // doesn't duplicate the prompt already shown in the collapsible.
          currentBlocks.push({
            type: "tool_result",
            tool_use_id: block.info.tool_call_id,
            output_preview: isAgent ? null : (resolvedOutput ?? null),
            is_error: false,
            ...(agentStats ? { agent_stats: agentStats } : {}),
          })
          inProgressToolCallIds.add(block.info.tool_call_id)
        }
        break
      }
    }
  }

  const timestamp = new Date(liveMessage.startedAt).toISOString()
  const turns = groups
    // 空回复也保留最后一个结束入口，避免异常退出后只剩用户消息。
    .filter(
      (group, index) =>
        group.blocks.length > 0 ||
        (liveMessage.completedAt != null && index === groups.length - 1)
    )
    .map((group, i) => ({
      id:
        group.id ??
        (i === 0
          ? `live-${conversationId}-${liveMessage.id}`
          : `live-${conversationId}-${liveMessage.id}-${i}`),
      role: group.role,
      blocks: group.blocks,
      timestamp: group.timestamp ?? timestamp,
    }))

  const result = { turns, inProgressToolCallIds }
  rememberStreamingTail(conversationId, liveMessage, result)
  if (cachedByConversation) {
    cachedByConversation.set(conversationId, result)
  } else {
    streamingTurnsCache.set(liveMessage, new Map([[conversationId, result]]))
  }
  return result
}

function upsertExternalIdIndex(
  index: Map<string, number>,
  previousExternalId: string | null,
  nextExternalId: string | null,
  conversationId: number
): Map<string, number> {
  const next = new Map(index)
  if (previousExternalId) {
    next.delete(previousExternalId)
  }
  if (nextExternalId) {
    next.set(nextExternalId, conversationId)
  }
  return next
}

function updateSessionInState(
  state: ConversationRuntimeState,
  conversationId: number,
  updater: (current: ConversationRuntimeSession) => ConversationRuntimeSession
): ConversationRuntimeState {
  const current =
    state.byConversationId.get(conversationId) ??
    createEmptySession(conversationId)
  const nextSession = updater(current)
  if (nextSession === current && state.byConversationId.has(conversationId)) {
    return state
  }
  const nextByConversationId = new Map(state.byConversationId)
  nextByConversationId.set(conversationId, nextSession)
  return { ...state, byConversationId: nextByConversationId }
}

/**
 * Stable content signature for a USER turn. The same prompt surfaces under two
 * unrelated id namespaces: a cross-client viewer's synthesized turn uses the
 * broadcast `message_id`, while the SAME prompt, once the agent has written it
 * to its JSONL transcript, comes back from the parser (in `detail.turns`) under
 * a parser-assigned id. Id-based dedup therefore can't recognize the two as one
 * message — only content can. Ids and timestamps are deliberately excluded.
 * The encoding is structurally unambiguous (JSON, so block boundaries can't
 * collide) and compares FULL payload — text verbatim and full image data — so a
 * genuinely different prompt is never mistaken for a match. That matters because
 * a match SUPPRESSES a visible user turn (see `APPEND_VIEWER_USER_TURN`), and it
 * runs only on the rare cross-client viewer append, so comparing full data is
 * fine. Unknown block types are serialized whole rather than collapsed to their
 * tag, so no distinguishing content is silently dropped.
 */
function userTurnContentKey(turn: MessageTurn): string {
  return JSON.stringify(
    turn.blocks.map((b) => {
      switch (b.type) {
        case "text":
          return { t: b.text }
        case "image":
          return {
            i: !b.data && b.uri ? "" : b.mime_type,
            d: b.data,
            u: b.data ? null : (b.uri ?? null),
          }
        default:
          return b
      }
    })
  )
}

function applyBackgroundSettlementToTurns(
  turns: MessageTurn[],
  settlement: PendingBackgroundSettlement
): { turns: MessageTurn[]; matched: boolean } {
  const marker =
    BACKGROUND_TASK_MARKER +
    JSON.stringify({
      task_id: settlement.taskId,
      status: settlement.status,
      summary: settlement.summary,
      result: settlement.result,
    })
  let matched = false
  let changed = false
  const nextTurns = turns.map((turn) => {
    let turnChanged = false
    const blocks = turn.blocks.map((block) => {
      if (
        block.type !== "tool_result" ||
        block.tool_use_id !== settlement.toolUseId
      ) {
        return block
      }
      matched = true
      if (block.output_preview === marker) return block
      changed = true
      turnChanged = true
      return { ...block, output_preview: marker }
    })
    return turnChanged ? { ...turn, blocks } : turn
  })
  return { turns: changed ? nextTurns : turns, matched }
}

function patchBackgroundSettlement(
  current: ConversationRuntimeSession,
  settlement: PendingBackgroundSettlement
): ConversationRuntimeSession {
  const local = applyBackgroundSettlementToTurns(current.localTurns, settlement)
  const optimistic = applyBackgroundSettlementToTurns(
    current.optimisticTurns,
    settlement
  )
  const detailResult = current.detail
    ? applyBackgroundSettlementToTurns(current.detail.turns, settlement)
    : null
  const matched =
    local.matched || optimistic.matched || detailResult?.matched === true
  const pending = matched
    ? current.pendingBackgroundSettlements.filter(
        (item) => item.toolUseId !== settlement.toolUseId
      )
    : [
        ...current.pendingBackgroundSettlements.filter(
          (item) => item.toolUseId !== settlement.toolUseId
        ),
        settlement,
      ]
  return {
    ...current,
    liveMessage: settleLiveBackgroundTask(current.liveMessage, settlement),
    localTurns: local.turns,
    optimisticTurns: optimistic.turns,
    detail:
      current.detail && detailResult
        ? { ...current.detail, turns: detailResult.turns }
        : current.detail,
    pendingBackgroundSettlements: pending,
  }
}

function drainBackgroundSettlements(
  turns: MessageTurn[],
  pending: PendingBackgroundSettlement[]
): { turns: MessageTurn[]; pending: PendingBackgroundSettlement[] } {
  let nextTurns = turns
  const remaining: PendingBackgroundSettlement[] = []
  for (const settlement of pending) {
    const result = applyBackgroundSettlementToTurns(nextTurns, settlement)
    nextTurns = result.turns
    if (!result.matched) remaining.push(settlement)
  }
  return { turns: nextTurns, pending: remaining }
}

function reducer(
  state: ConversationRuntimeState,
  action: Action
): ConversationRuntimeState {
  switch (action.type) {
    case "FETCH_DETAIL_START":
      return updateSessionInState(state, action.conversationId, (current) => ({
        ...current,
        detailLoading: true,
        detailError: null,
      }))

    case "FETCH_DETAIL_SUCCESS": {
      const current =
        state.byConversationId.get(action.conversationId) ??
        createEmptySession(action.conversationId)
      const nextExternalId = action.detail.summary.external_id ?? null

      // DB data is authoritative for completed turns. Normally clear all the
      // in-flight buffers (localTurns/optimisticTurns/liveMessage). Preserve
      // them when the user actively sent a message and is awaiting the agent
      // response (awaiting_persist), OR the caller asked to keep the live state
      // via `preserveLive` (the sub-agent dialog, folding the persisted user
      // kickoff in while the child still streams/just-finished its reply — the
      // bridged/promoted reply must outlive the fetch so a late partial can't
      // momentarily replace it).
      //
      // A detail that carries `in_flight_user_turn_id` is itself a MID-TURN
      // snapshot (the backend only stamps it while a turn is running). Such a
      // response must not clobber a more-complete live/promoted reply: a stale one
      // landing just after `completeTurn` promoted the reply would otherwise clear
      // `localTurns`, and the next live turn's in-flight suppression (keyed off the
      // stale id) could then hide that completed reply. So treat it like
      // `preserveLive` and keep every live buffer; a settled (non-in-flight) load
      // replaces them authoritatively.
      const detailIsInFlight = action.detail.in_flight_user_turn_id != null
      const isActivelyInteracting =
        current.syncState === "awaiting_persist" ||
        action.preserveLive === true ||
        detailIsInFlight
      const keepAllLiveBuffers =
        action.preserveLive === true || detailIsInFlight
      const detailWatermark = action.detail.transcript_watermark ?? null
      const retainedBackground =
        detailWatermark === null
          ? current.backgroundTurns
          : current.backgroundTurns.filter(
              (entry) => entry.watermark > detailWatermark
            )

      const nextSession: ConversationRuntimeSession = {
        ...current,
        detail: mergeRefreshedConversationHistory(
          current.detail,
          action.detail
        ),
        detailLoading: false,
        detailError: null,
        externalId: nextExternalId ?? current.externalId,
        sessionStats: action.detail.session_stats ?? current.sessionStats,
        backgroundTurns:
          retainedBackground.length === current.backgroundTurns.length
            ? current.backgroundTurns
            : retainedBackground,
        ...(isActivelyInteracting
          ? keepAllLiveBuffers
            ? {}
            : { localTurns: [] }
          : { localTurns: [], optimisticTurns: [], liveMessage: null }),
      }

      const nextByConversationId = new Map(state.byConversationId)
      nextByConversationId.set(action.conversationId, nextSession)
      const nextExternalIndex = upsertExternalIdIndex(
        state.conversationIdByExternalId,
        current.externalId,
        nextExternalId ?? current.externalId,
        action.conversationId
      )

      return {
        byConversationId: nextByConversationId,
        conversationIdByExternalId: nextExternalIndex,
      }
    }

    case "FETCH_DETAIL_ERROR":
      return updateSessionInState(state, action.conversationId, (current) => ({
        ...current,
        detailLoading: false,
        detailError: action.error,
      }))

    case "PREPEND_HISTORY_SUCCESS":
      return updateSessionInState(state, action.conversationId, (current) => {
        if (!current.detail) return current
        return {
          ...current,
          detail: mergeEarlierConversationHistory(
            current.detail,
            action.detail
          ),
          detailLoading: false,
          detailError: null,
        }
      })

    case "COMPLETE_TURN": {
      const current = state.byConversationId.get(action.conversationId)
      if (!current) return state

      // Idempotency guard — a single turn can be promoted twice when the
      // panel's connStatus-edge effect and ConversationDetailPanel's
      // background turn_complete listener both fire (e.g. when the bg
      // listener's tab-membership check misses the new-conversation race
      // and proceeds). The first call drains liveMessage + optimisticTurns
      // into localTurns and lands syncState=idle; a second pass with a
      // caller-provided action.liveMessage would otherwise rebuild
      // streamingTurns from action.liveMessage and append them on top of
      // the already-promoted turns, producing a duplicated assistant
      // message in the timeline. If the session is already drained, the
      // turn is a no-op regardless of action.liveMessage.
      if (
        current.liveMessage === null &&
        current.optimisticTurns.length === 0 &&
        current.syncState === "idle"
      ) {
        // Surface the unexpected double-invocation so future regressions
        // are noticed in the console rather than silently swallowed.
        // Reaching this branch means an upstream guard (e.g. the bg
        // listener's tab-membership check) failed to dedupe.
        console.warn(
          "[conversation-runtime] COMPLETE_TURN dispatched on an already-drained session; ignoring",
          { conversationId: action.conversationId }
        )
        return state
      }

      // Prefer the caller-provided liveMessage when present. `current.liveMessage`
      // is kept in sync by the connection dispatch's liveMessage sink (see
      // `registerLiveMessageSink` in the connections context), which writes
      // synchronously as each batch is applied — so by turn-end it already holds
      // the final chunk. The conversation panel omits it (it no longer subscribes
      // to conn.liveMessage) and relies on this sink-synced fallback; the
      // background turn_complete listener likewise passes nothing. The sub-agent
      // dialog's child bridge still passes its liveMessage explicitly.
      const sourceLiveMessage =
        action.liveMessage !== undefined
          ? action.liveMessage
          : current.liveMessage

      if (sourceLiveMessage) {
        rememberTurnTimings(
          `live-${current.conversationId}-${sourceLiveMessage.id}`,
          measuredTurnTimings(sourceLiveMessage)
        )
      }

      // Convert liveMessage to completed MessageTurns (split into rounds)
      const streamingTurns = sourceLiveMessage
        ? completeTurnTiming(
            buildStreamingTurnsFromLiveMessage(
              current.conversationId,
              sourceLiveMessage
            ).turns,
            {
              startedAt: sourceLiveMessage.startedAt,
              completedAt: sourceLiveMessage.completedAt ?? Date.now(),
            }
          )
        : []

      // Promote: optimisticTurns + streamingTurns → localTurns. Dedup by turn
      // id (keep the latest copy) so a re-promotion of an already-promoted turn
      // doesn't leave two same-id turns in `localTurns`. This happens when the
      // background `turn_complete` listener races the panel's own promotion
      // after the same liveMessage was re-bridged: the first COMPLETE_TURN puts
      // a snapshot into localTurns, the live turn re-streams under the same id,
      // and a second COMPLETE_TURN would append it again. Identical ids mean the
      // same underlying turn, so the later (most complete) copy supersedes.
      const promotedRaw = [
        ...current.localTurns,
        ...current.optimisticTurns,
        ...streamingTurns,
      ]
      const promotedLastIndexById = new Map<string, number>()
      promotedRaw.forEach((turn, i) => promotedLastIndexById.set(turn.id, i))
      const promoted =
        promotedLastIndexById.size === promotedRaw.length
          ? promotedRaw
          : promotedRaw.filter(
              (turn, i) => promotedLastIndexById.get(turn.id) === i
            )
      const drained = drainBackgroundSettlements(
        promoted,
        current.pendingBackgroundSettlements
      )

      return updateSessionInState(state, action.conversationId, () => ({
        ...current,
        localTurns: drained.turns,
        turnCompletions: recordTurnCompletion(
          current.turnCompletions,
          sourceLiveMessage,
          [...current.optimisticTurns, ...streamingTurns]
        ),
        pendingBackgroundSettlements: drained.pending,
        optimisticTurns: [],
        liveMessage: null,
        syncState: "idle",
        activeTurnToken: null,
      }))
    }

    case "APPLY_BACKGROUND_ACTIVITY": {
      if (action.turns.length === 0) return state
      return updateSessionInState(state, action.conversationId, (current) => {
        const indexById = new Map<string, number>()
        current.backgroundTurns.forEach((entry, index) => {
          indexById.set(entry.turn.id, index)
        })
        const entries = current.backgroundTurns.slice()
        for (const turn of action.turns) {
          const entry = { turn, watermark: action.watermark }
          const index = indexById.get(turn.id)
          if (index === undefined) {
            indexById.set(turn.id, entries.length)
            entries.push(entry)
          } else {
            entries[index] = entry
          }
        }
        const bounded =
          entries.length > BACKGROUND_OVERLAY_HARD_CAP
            ? entries.slice(entries.length - BACKGROUND_OVERLAY_HARD_CAP)
            : entries
        return { ...current, backgroundTurns: bounded }
      })
    }

    case "RESOLVE_BACKGROUND_TASK": {
      const current = state.byConversationId.get(action.conversationId)
      if (!current) return state
      return updateSessionInState(state, action.conversationId, () =>
        patchBackgroundSettlement(current, action.settlement)
      )
    }

    case "APPEND_OPTIMISTIC_TURN":
      return updateSessionInState(state, action.conversationId, (current) => ({
        ...current,
        optimisticTurns: [...current.optimisticTurns, action.turn],
        syncState: "awaiting_persist",
        activeTurnToken: action.turnToken,
        historyAssistantBaseline: batchStartHistoryBaseline(
          current,
          action.turn.id
        ),
      }))

    case "REMOVE_OPTIMISTIC_TURN": {
      const current = state.byConversationId.get(action.conversationId)
      if (!current) return state
      const remaining = current.optimisticTurns.filter(
        (t) => t.id !== action.id
      )
      // Not found → no-op (avoid a needless re-render / identity change).
      if (remaining.length === current.optimisticTurns.length) return state
      return updateSessionInState(state, action.conversationId, (s) => ({
        ...s,
        optimisticTurns: remaining,
        // Drop back to idle once the last in-flight optimistic turn is rolled
        // back, so the `awaiting_persist` set on append doesn't linger and
        // suppress the next detail reconciliation. Concurrent optimistic turns
        // (if any) keep us awaiting_persist.
        syncState: remaining.length === 0 ? "idle" : s.syncState,
      }))
    }

    case "APPEND_VIEWER_USER_TURN": {
      const current =
        state.byConversationId.get(action.conversationId) ??
        createEmptySession(action.conversationId)
      const id = action.turn.id
      const nextBaseline = batchStartHistoryBaseline(current, id)
      const captureOnly = (): ConversationRuntimeState =>
        nextBaseline === current.historyAssistantBaseline
          ? state
          : updateSessionInState(state, action.conversationId, (session) => ({
              ...session,
              historyAssistantBaseline: nextBaseline,
            }))
      // EXACT-id dedup (not a heuristic): the sender's OWN optimistic turn
      // shares this id — the UI threaded its optimistic turn id to the backend,
      // which echoed it as the `user_message` message_id — so the sender drops
      // its own echo here. Also covers an already-promoted turn (localTurns) and
      // a snapshot re-deliver. Keyed on exact id so an UNRELATED optimistic turn
      // on a co-controlling client never suppresses a DIFFERENT sender's prompt.
      //
      // `detail.turns` is checked too: while a turn is in flight the detail
      // endpoint stamps the persisted in-flight user turn with this same
      // broadcast id (see `apply_in_flight_message_id` in the backend), so the
      // synthesized copy defers to the persisted turn in its correct position.
      // This covers OpenCode and Gemini, whose transcript tail mid-stream is
      // `[.., user X, partial assistant Y]` rather than ending at the user turn —
      // the content guard below (which only matches a trailing user turn) can't
      // see X, but the backend stamp (matched by content + turn-start recency)
      // makes this id match X directly.
      //
      // Role-scoped to USER turns: every legitimate match (the sender's optimistic
      // turn, a promoted local turn, the stamped persisted prompt) is a user turn.
      // Requiring the role guards against an id collision — an unrelated ASSISTANT
      // turn that happens to share this id (only reachable via a client id that
      // slipped into another namespace) must never suppress the new prompt.
      if (
        current.optimisticTurns.some((t) => t.id === id && t.role === "user") ||
        current.localTurns.some((t) => t.id === id && t.role === "user") ||
        (current.detail?.turns.some((t) => t.id === id && t.role === "user") ??
          false)
      ) {
        return captureOnly()
      }
      // CONTENT dedup against persisted history. The exact-id guard above is
      // blind to the prompt once the agent has written it to its JSONL
      // transcript and it has been reloaded into `detail.turns`: the parser
      // assigns it an unrelated id there, so the synthesized turn (keyed by the
      // broadcast message_id) and the persisted turn never share an id. Without
      // this, a viewer that attaches mid-stream after the prompt was persisted
      // renders the user message twice.
      //
      // Suppress ONLY when the synthesized prompt equals the LAST persisted turn
      // AND that turn is a user turn — i.e. the transcript currently ends exactly
      // at the in-flight prompt, its reply still streaming in `liveMessage` and
      // not yet written (the normal mid-stream shape for Claude/Codex, whose
      // assistant turn is appended to the JSONL only on completion). We must NOT
      // look past a trailing assistant turn: a PREVIOUS, already-answered user
      // turn with identical text (e.g. a repeated "continue") ends with its
      // completed assistant reply, so doing so would wrongly suppress a genuinely
      // new prompt the transcript hasn't captured yet. When in doubt we keep the
      // synthesized turn visible — a transient duplicate is recoverable, a hidden
      // prompt is not. (Agents that persist a PARTIAL assistant turn mid-stream —
      // OpenCode and Gemini — end with that partial rather than the user turn, so
      // they fall through this content guard; the backend instead stamps their
      // persisted user turn with this broadcast id, handled by the exact-id guard
      // above.)
      //
      // Invariant: a trailing persisted user turn is the in-flight prompt. If a
      // prior run instead left a bare trailing user turn (crash/cancel before any
      // reply) and the user re-sends identical text, this self-corrects — the new
      // prompt is written to the transcript near-instantly, becoming the trailing
      // turn, at which point suppression of the (now redundant) synthesized copy
      // is correct. The only-suppress-on-exact-trailing-match keeps the worst case
      // a sub-second transient, never a stuck hidden prompt.
      const persistedTurns = current.detail?.turns
      const lastPersisted = persistedTurns?.[persistedTurns.length - 1]
      if (
        lastPersisted?.role === "user" &&
        userTurnContentKey(lastPersisted) === userTurnContentKey(action.turn)
      ) {
        return captureOnly()
      }
      // Append as an optimistic turn so it flows through the EXISTING promotion
      // (COMPLETE_TURN → localTurns) and reset-on-fetch machinery, identical to
      // the owner's own user turn. Deliberately does NOT set
      // `syncState: "awaiting_persist"` — the viewer didn't send, so a later
      // detail fetch should cleanly replace the synthesized turn with persisted
      // truth (awaiting_persist would preserve it and risk a duplicate).
      return updateSessionInState(state, action.conversationId, (s) => ({
        ...s,
        optimisticTurns: [...s.optimisticTurns, action.turn],
        historyAssistantBaseline: nextBaseline,
      }))
    }

    case "SET_LIVE_MESSAGE": {
      const current = state.byConversationId.get(action.conversationId)

      // Avoid creating a ghost session when clearing liveMessage on a deleted session
      if (!current && action.liveMessage === null) return state

      const session = current ?? createEmptySession(action.conversationId)

      // Guard: prevent stale liveMessage from ACP reconnects overriding
      // persisted data. When a session has no active liveMessage and no
      // pending interaction (idle without a live turn), a SET_LIVE_MESSAGE
      // from a reconnected ACP connection carries the completed response
      // that is already in localTurns/detail.turns.
      // Accepting it would cause duplicate assistant text in the timeline.
      // Also block during cold loading (detailLoading) — the reconnect
      // liveMessage arrives before DB data, causing overlap after fetch.
      const hasExistingTurns =
        (session.detail?.turns.length ?? 0) > 0 || session.localTurns.length > 0
      if (
        !action.isLive &&
        action.liveMessage !== null &&
        session.liveMessage === null &&
        session.syncState !== "awaiting_persist" &&
        (hasExistingTurns || session.detailLoading)
      ) {
        // 先收到停止状态、后收到结束原因时，仅补齐结算信息，不重放已归档正文。
        if (
          action.liveMessage.stopReason &&
          action.liveMessage.completedAt != null
        ) {
          const turns = buildStreamingTurnsFromLiveMessage(
            action.conversationId,
            action.liveMessage
          ).turns
          return updateSessionInState(state, action.conversationId, () => ({
            ...session,
            turnCompletions: recordTurnCompletion(
              session.turnCompletions,
              action.liveMessage,
              turns
            ),
          }))
        }
        return state
      }

      return updateSessionInState(state, action.conversationId, () => ({
        ...session,
        liveMessage: action.liveMessage,
      }))
    }

    case "SET_EXTERNAL_ID": {
      const current =
        state.byConversationId.get(action.conversationId) ??
        createEmptySession(action.conversationId)
      const nextSession: ConversationRuntimeSession = {
        ...current,
        externalId: action.externalId,
      }
      const nextByConversationId = new Map(state.byConversationId)
      nextByConversationId.set(action.conversationId, nextSession)
      const nextExternalIndex = upsertExternalIdIndex(
        state.conversationIdByExternalId,
        current.externalId,
        action.externalId,
        action.conversationId
      )
      return {
        byConversationId: nextByConversationId,
        conversationIdByExternalId: nextExternalIndex,
      }
    }

    case "SET_DB_CONVERSATION_ID": {
      const current = state.byConversationId.get(action.conversationId)
      if (current?.dbConversationId === action.dbConversationId) return state
      const base = current ?? createEmptySession(action.conversationId)
      const nextByConversationId = new Map(state.byConversationId)
      nextByConversationId.set(action.conversationId, {
        ...base,
        dbConversationId: action.dbConversationId,
      })
      return { ...state, byConversationId: nextByConversationId }
    }

    case "SET_SYNC_STATE":
      return updateSessionInState(state, action.conversationId, (current) => ({
        ...current,
        syncState: action.syncState,
      }))

    case "MIGRATE_CONVERSATION": {
      if (action.fromConversationId === action.toConversationId) return state
      const from = state.byConversationId.get(action.fromConversationId)
      if (!from) return state
      const to =
        state.byConversationId.get(action.toConversationId) ??
        createEmptySession(action.toConversationId)

      const mergedLiveMessage = to.liveMessage ?? from.liveMessage

      const merged: ConversationRuntimeSession = {
        ...to,
        ...from,
        conversationId: action.toConversationId,
        detail: to.detail ?? from.detail,
        detailLoading: to.detailLoading || from.detailLoading,
        detailError: to.detailError ?? from.detailError,
        localTurns: [...from.localTurns, ...to.localTurns],
        turnCompletions: mergeTurnCompletions(
          from.turnCompletions,
          to.turnCompletions
        ),
        optimisticTurns: [...from.optimisticTurns, ...to.optimisticTurns],
        liveMessage: mergedLiveMessage,
        syncState: to.syncState !== "idle" ? to.syncState : from.syncState,
        activeTurnToken: to.activeTurnToken ?? from.activeTurnToken,
        liveOwnsActiveTurn: to.liveOwnsActiveTurn || from.liveOwnsActiveTurn,
        delegationKickoffText:
          to.delegationKickoffText ?? from.delegationKickoffText,
        historyAssistantBaseline:
          from.historyAssistantBaseline ?? to.historyAssistantBaseline,
      }

      const nextByConversationId = new Map(state.byConversationId)
      nextByConversationId.delete(action.fromConversationId)
      nextByConversationId.set(action.toConversationId, merged)

      const nextExternalIndex = new Map(state.conversationIdByExternalId)
      for (const [externalId, conversationId] of nextExternalIndex.entries()) {
        if (conversationId === action.fromConversationId) {
          nextExternalIndex.set(externalId, action.toConversationId)
        }
      }
      if (merged.externalId) {
        nextExternalIndex.set(merged.externalId, action.toConversationId)
      }

      return {
        byConversationId: nextByConversationId,
        conversationIdByExternalId: nextExternalIndex,
      }
    }

    case "PATCH_TURN_METADATA": {
      const current = state.byConversationId.get(action.conversationId)
      if (!current || current.localTurns.length === 0) return state

      const patchedTurns = [...current.localTurns]
      let changed = false
      for (const patch of action.turnPatches) {
        const turn = patchedTurns[patch.index]
        if (!turn) continue
        const newUsage =
          patch.usage?.confirmed_points !== undefined ||
          patch.usage?.estimated_points != null
            ? patch.usage
            : (turn.usage ?? patch.usage)
        const newDuration = turn.duration_ms ?? patch.duration_ms
        const newModel = turn.model ?? patch.model
        const newCompletedAt = turn.completed_at ?? patch.completed_at
        const forkMessageId = turn.fork_message_id ?? patch.fork_message_id
        if (
          forkMessageId !== turn.fork_message_id ||
          newUsage !== turn.usage ||
          newDuration !== turn.duration_ms ||
          newModel !== turn.model ||
          newCompletedAt !== turn.completed_at
        ) {
          patchedTurns[patch.index] = {
            ...turn,
            fork_message_id: forkMessageId,
            usage: newUsage,
            duration_ms: newDuration,
            model: newModel,
            completed_at: newCompletedAt,
          }
          changed = true
        }
      }

      if (!changed && !action.sessionStats) return state

      const patchedDetail =
        current.detail && action.sessionStats
          ? { ...current.detail, session_stats: action.sessionStats }
          : current.detail

      return updateSessionInState(state, action.conversationId, () => ({
        ...current,
        localTurns: changed ? patchedTurns : current.localTurns,
        detail: patchedDetail,
        sessionStats: action.sessionStats ?? current.sessionStats,
      }))
    }

    case "SET_PENDING_CLEANUP":
      return updateSessionInState(state, action.conversationId, (current) => ({
        ...current,
        pendingCleanup: action.pendingCleanup,
      }))

    case "SET_LIVE_OWNS_ACTIVE_TURN": {
      const current = state.byConversationId.get(action.conversationId)
      // No-op (don't materialize a session) when clearing an absent one with
      // no kickoff text to record.
      if (!current && !action.value && action.kickoffText == null) return state
      // `undefined` kickoffText leaves the stored value untouched.
      const nextKickoff =
        action.kickoffText !== undefined
          ? action.kickoffText
          : (current?.delegationKickoffText ?? null)
      if (
        current &&
        current.liveOwnsActiveTurn === action.value &&
        current.delegationKickoffText === nextKickoff
      ) {
        return state
      }
      return updateSessionInState(state, action.conversationId, (s) => ({
        ...s,
        liveOwnsActiveTurn: action.value,
        delegationKickoffText: nextKickoff,
      }))
    }

    case "SET_ACP_LOAD_ERROR":
      return updateSessionInState(state, action.conversationId, (current) => ({
        ...current,
        acpLoadError: action.error,
      }))

    case "EVICT_CONVERSATION_CONTENT": {
      const current = state.byConversationId.get(action.conversationId)
      if (!current) return state
      const nextByConversationId = new Map(state.byConversationId)
      nextByConversationId.set(action.conversationId, {
        ...createEmptySession(action.conversationId),
        externalId: current.externalId,
        dbConversationId: current.dbConversationId,
        sessionStats: current.sessionStats,
      })
      return { ...state, byConversationId: nextByConversationId }
    }

    case "REMOVE_CONVERSATION": {
      const current = state.byConversationId.get(action.conversationId)
      if (!current) return state
      const nextByConversationId = new Map(state.byConversationId)
      nextByConversationId.delete(action.conversationId)
      const nextExternalIndex = new Map(state.conversationIdByExternalId)
      if (current.externalId) {
        nextExternalIndex.delete(current.externalId)
      }
      return {
        byConversationId: nextByConversationId,
        conversationIdByExternalId: nextExternalIndex,
      }
    }

    case "RESET":
      return initialState
  }
}

// ─────────────────────────────────────────────────────────────────────────
// Store wiring
// ─────────────────────────────────────────────────────────────────────────

export interface RuntimeActions {
  fetchDetail: (conversationId: number) => void
  loadEarlierHistory: (conversationId: number) => void
  refetchDetail: (
    conversationId: number,
    options?: { preserveLive?: boolean }
  ) => void
  syncTurnMetadata: (
    dbConversationId: number,
    runtimeConversationId?: number
  ) => () => void
  completeTurn: (
    conversationId: number,
    liveMessage?: LiveMessage | null
  ) => void
  appendOptimisticTurn: (
    conversationId: number,
    turn: MessageTurn,
    turnToken: string
  ) => void
  removeOptimisticTurn: (conversationId: number, id: string) => void
  appendViewerUserTurn: (conversationId: number, turn: MessageTurn) => void
  applyBackgroundActivity: (
    conversationId: number,
    turns: MessageTurn[],
    watermark: number
  ) => void
  resolveBackgroundTask: (
    conversationId: number,
    settlement: PendingBackgroundSettlement
  ) => void
  setLiveMessage: (
    conversationId: number,
    liveMessage: LiveMessage | null,
    isLive?: boolean
  ) => void
  setExternalId: (conversationId: number, externalId: string | null) => void
  setDbConversationId: (
    conversationId: number,
    dbConversationId: number | null
  ) => void
  setSyncState: (
    conversationId: number,
    syncState: ConversationSyncState
  ) => void
  migrateConversation: (
    fromConversationId: number,
    toConversationId: number
  ) => void
  setPendingCleanup: (conversationId: number, pendingCleanup: boolean) => void
  setAcpLoadError: (conversationId: number, error: string | null) => void
  setLiveOwnsActiveTurn: (
    conversationId: number,
    value: boolean,
    kickoffText?: string | null
  ) => void
  evictConversationContent: (conversationId: number) => void
  removeConversation: (conversationId: number) => void
  reset: () => void
}

interface ConversationRuntimeStore extends ConversationRuntimeState {
  actions: RuntimeActions
}

/** Shape returned by the `useConversationRuntime()` compatibility shim. */
export interface ConversationRuntimeContextValue extends RuntimeActions {
  getSession: (conversationId: number) => ConversationRuntimeSession | null
  getConversationIdByExternalId: (externalId: string) => number | null
  getTimelineTurns: (conversationId: number) => ConversationTimelineTurn[]
}

// Timeline cache keyed by the session OBJECT (not the id). Each reducer step
// allocates a fresh session object only for the conversation it touches and
// preserves the reference for every other conversation, so an unrelated
// dispatch (another tab's streaming token) leaves this conversation's session
// ref — and therefore its cached timeline array — untouched. A WeakMap lets an
// entry be collected once its session object is dropped from state (replaced on
// update, or removed on REMOVE_CONVERSATION / RESET / migration), so the
// transitively-retained transcript (detail.turns, live message, images, diffs)
// never leaks in a long-lived desktop session. Keying by session is sound
// because each session object belongs to exactly one conversation id.
let timelineCache = new WeakMap<
  ConversationRuntimeSession,
  ConversationTimelineTurn[]
>()

const persistedTimelineCache = new WeakMap<
  MessageTurn[],
  Map<number, ConversationTimelineTurn[]>
>()

function persistedTimeline(
  turns: MessageTurn[],
  conversationId: number
): ConversationTimelineTurn[] {
  const byConversation = persistedTimelineCache.get(turns)
  const cached = byConversation?.get(conversationId)
  if (cached) return cached
  const entries = turns.map((turn, index) => ({
    key: `persisted-${conversationId}-${turn.id}-${index}`,
    turn,
    phase: "persisted" as const,
  }))
  if (byConversation) byConversation.set(conversationId, entries)
  else persistedTimelineCache.set(turns, new Map([[conversationId, entries]]))
  return entries
}

// Per-conversation fetch-generation counter. Each fetchDetail / refetchDetail /
// removeConversation bumps the counter for that conversationId; an outstanding
// fetch captures the value it was issued with and refuses to dispatch its
// success/error if the counter has moved on. Closes the stale-response-overwrite
// and resurrection-after-remove races. Cells are kept indefinitely (small int
// per conversation); a cleanup sweep isn't needed for the expected cardinality.
const fetchGeneration = new Map<number, number>()

function bumpFetchGeneration(conversationId: number): number {
  const next = (fetchGeneration.get(conversationId) ?? 0) + 1
  fetchGeneration.set(conversationId, next)
  return next
}

function isLatestGeneration(
  conversationId: number,
  generation: number
): boolean {
  return fetchGeneration.get(conversationId) === generation
}

function mergeTimelineByTimestamp(
  left: ConversationTimelineTurn[],
  right: ConversationTimelineTurn[]
): ConversationTimelineTurn[] {
  if (left.length === 0) return right
  if (right.length === 0) return left
  const merged: ConversationTimelineTurn[] = []
  let leftIndex = 0
  let rightIndex = 0
  while (leftIndex < left.length && rightIndex < right.length) {
    const leftTime = Date.parse(left[leftIndex].turn.timestamp) || 0
    const rightTime = Date.parse(right[rightIndex].turn.timestamp) || 0
    if (leftTime <= rightTime) {
      merged.push(left[leftIndex])
      leftIndex += 1
    } else {
      merged.push(right[rightIndex])
      rightIndex += 1
    }
  }
  while (leftIndex < left.length) {
    merged.push(left[leftIndex])
    leftIndex += 1
  }
  while (rightIndex < right.length) {
    merged.push(right[rightIndex])
    rightIndex += 1
  }
  return merged
}

/**
 * Build the render timeline for a conversation from its runtime session,
 * memoized per session object via `timelineCache`. Verbatim port of the former
 * `getTimelineTurns` context callback; reads `state` explicitly so it can be
 * used both as a `useConversationRuntimeStore` selector body
 * (`selectTimelineTurns`) and via `getState()` in callbacks (`getTimelineTurns`).
 */
function computeTimeline(
  state: ConversationRuntimeState,
  conversationId: number
): ConversationTimelineTurn[] {
  const session = state.byConversationId.get(conversationId)
  if (!session) return EMPTY_TIMELINE

  const cached = timelineCache.get(session)
  if (cached) return cached

  // Phase 1: DB historical turns.
  // When liveOwnsActiveTurn is set (sub-agent dialog), the live/local reply
  // is authoritative for the child's current (only) reply. Strip any
  // persisted assistant turns while there's a live or just-promoted local
  // reply in this session — only the kickoff prefix (everything before the
  // first assistant turn) is shown from the DB. This eliminates the
  // partial-plus-live duplicate for all timing scenarios, including a
  // connection-id-null open where we can't read the live store during fetch.
  //
  // Delegation children are SINGLE-REPLY (one-shot): stripping from the
  // first assistant turn onward removes exactly the persisted copy of that
  // one reply. (A hypothetical multi-turn child would have earlier replies
  // hidden during the live/grace window — not a case the viewer supports.)
  const rawPersistedTurns = session.detail?.turns ?? []
  const hasLiveOrLocalReply =
    session.liveOwnsActiveTurn &&
    (session.liveMessage !== null || session.localTurns.length > 0)
  const firstAssistantIdx = hasLiveOrLocalReply
    ? rawPersistedTurns.findIndex((t) => t.role === "assistant")
    : -1
  const persistedTurns =
    hasLiveOrLocalReply && firstAssistantIdx !== -1
      ? rawPersistedTurns.slice(0, firstAssistantIdx)
      : rawPersistedTurns

  // Suppress the persisted PARTIAL in-flight reply for a non-delegation
  // cross-client viewer. While a reply is streaming, some agents (OpenCode,
  // Gemini) persist a partial assistant turn for it under a parser id; loaded
  // into `detail` it sits beside the live reply (a separate assistant turn
  // under a `live-…` id), and `mergeConsecutiveAssistantTurns` concatenates
  // the two — so the already-persisted head (e.g. the first reasoning block)
  // renders twice. Hide that persisted partial, but ONLY while `liveMessage`
  // is in hand: the live stream carries the full reply (the attach snapshot is
  // built atomically and includes it), so this only ever hides from render
  // what the live stream is concurrently showing — never dropping a reply we
  // can't re-show. A promoted reply with the same prompt receipt also covers
  // its stale in-flight snapshot until a settled history refresh arrives.
  //
  // The in-flight prompt is identified authoritatively by the backend, which
  // reports the id of the persisted user turn it stamped as the in-flight one
  // (`detail.in_flight_user_turn_id`). This is robust where a frontend anchor
  // is not: the viewer's synthesized prompt may be suppressed (the persisted
  // copy already carries the broadcast id), and `liveMessage.startedAt` is the
  // client clock on the streaming path — neither can locate the prompt across
  // machines. When the new prompt isn't persisted yet the backend reports no
  // id, so an earlier completed round's reply is never mistaken for a partial.
  const inFlightPromptId = session.detail?.in_flight_user_turn_id ?? null
  // 回合刚完成时，本地回复已从 liveMessage 移入 localTurns。
  // 仍以同一已落盘用户回执界定旧快照，直到完整历史接管。
  const localReplyOwnsSnapshot =
    inFlightPromptId !== null &&
    session.localTurns.some(
      (turn, index, turns) =>
        turn.role === "user" &&
        turn.id === inFlightPromptId &&
        turns[index + 1]?.role === "assistant"
    )
  const activePromptMatchesSnapshot =
    session.liveMessage !== null &&
    (!session.optimisticTurns.length ||
      session.optimisticTurns.some((turn) => turn.id === inFlightPromptId))
  const inFlightPromptIdx =
    !hasLiveOrLocalReply &&
    (activePromptMatchesSnapshot || localReplyOwnsSnapshot) &&
    inFlightPromptId !== null
      ? persistedTurns.findIndex(
          (t) => t.role === "user" && t.id === inFlightPromptId
        )
      : -1
  const visiblePersistedTurns =
    inFlightPromptIdx === -1
      ? persistedTurns
      : persistedTurns.filter(
          (t, i) => i <= inFlightPromptIdx || t.role !== "assistant"
        )

  // 稳定历史前缀只构造一次；每次流式更新复用相同条目。
  // 后面的 kickoff 会修改数组，因此保留独立数组，不修改缓存。
  const persisted = [
    ...persistedTimeline(visiblePersistedTurns, conversationId),
  ]

  // Synthetic delegation kickoff. The child agent CLI writes its JSONL
  // transcript asynchronously, so the persisted detail can lag the live
  // stream by up to seconds — during which `persistedTurns` carries no user
  // turn and the dialog would show the streaming reply with no kickoff above
  // it. When this is a delegation-child viewer (`liveOwnsActiveTurn`) and no
  // persisted user turn has surfaced yet, synthesize the kickoff from the
  // known parent task text so it shows immediately. The moment the real
  // persisted user turn lands, this condition turns off and the authentic
  // turn is used instead — no duplicate, no cleanup needed.
  if (
    session.liveOwnsActiveTurn &&
    session.delegationKickoffText &&
    !persistedTurns.some((t) => t.role === "user")
  ) {
    persisted.unshift({
      key: `kickoff-${conversationId}`,
      turn: {
        id: `kickoff-${conversationId}`,
        role: "user",
        blocks: [{ type: "text", text: session.delegationKickoffText }],
        // Best-effort timestamp: the persisted summary (once loaded) or the
        // live reply's start; falls back to "" only in the brief window
        // before either exists. Consumers in the render path tolerate "";
        // the fallbacks keep date formatters off an empty string in the
        // common case.
        timestamp:
          session.detail?.summary.created_at ??
          (session.liveMessage
            ? new Date(session.liveMessage.startedAt).toISOString()
            : ""),
      },
      phase: "persisted",
    })
  }

  // Phase 2: Locally completed turns (promoted optimistic + completed streaming)
  const completedHistoryPrompts = new Set<string>()
  if (inFlightPromptId && session.localTurns.length) {
    let promptId: string | undefined
    for (const turn of persistedTurns) {
      if (turn.role === "user") {
        if (turn.id === inFlightPromptId) break
        promptId = turn.id
      } else if (promptId && turn.role === "assistant") {
        completedHistoryPrompts.add(promptId)
      }
    }
  }
  let localPromptId: string | undefined
  const visibleLocal = completedHistoryPrompts.size
    ? session.localTurns.filter((turn) => {
        if (turn.role === "user") localPromptId = turn.id
        return (
          turn.role !== "assistant" ||
          !localPromptId ||
          !completedHistoryPrompts.has(localPromptId)
        )
      })
    : session.localTurns
  const local: ConversationTimelineTurn[] = visibleLocal.map((turn, index) => ({
    key: `local-${conversationId}-${turn.id}-${index}`,
    turn,
    phase: "persisted",
  }))
  const background: ConversationTimelineTurn[] = session.backgroundTurns.map(
    (entry) => ({
      key: `background-${conversationId}-${entry.turn.id}`,
      turn: entry.turn,
      phase: "persisted" as const,
    })
  )
  const localAndBackground = mergeTimelineByTimestamp(local, background)

  // Phase 3: Optimistic turns (pending user messages)
  const optimistic: ConversationTimelineTurn[] = session.optimisticTurns.map(
    (turn, index) => ({
      key: `optimistic-${conversationId}-${turn.id}-${index}`,
      turn,
      phase: "optimistic",
    })
  )

  // Phase 4: Streaming turns (live agent response, split into rounds)
  const streamingMessage = session.liveMessage
  const built = streamingMessage
    ? buildStreamingTurnsFromLiveMessage(conversationId, streamingMessage)
    : null

  const result = [...persisted, ...localAndBackground, ...optimistic]

  if (built) {
    for (const [i, turn] of built.turns.entries()) {
      result.push({
        key: `streaming-${conversationId}-${streamingMessage?.id ?? "unknown"}-${i}`,
        turn,
        phase: "streaming",
        inProgressToolCallIds: built.inProgressToolCallIds,
      })
    }
  }

  // Invariant: the timeline never contains two turns with the same id. A
  // premature/duplicate COMPLETE_TURN (e.g. the background `turn_complete`
  // listener in ConversationDetailPanel racing the panel's own promotion)
  // can leave the in-flight turn in BOTH `localTurns` (a promoted snapshot)
  // and the still-streaming `liveMessage`, or — after a final re-promotion
  // once the same liveMessage was re-bridged — twice in `localTurns`. All
  // copies are built by `buildStreamingTurnsFromLiveMessage` from that one
  // liveMessage, so they share `live-<cid>-<liveMessageId>[-i]` ids.
  // Rendering both duplicates the whole assistant turn (visible doubling +
  // React duplicate-key warnings once `mergeConsecutiveAssistantTurns`
  // flat-maps their parts).
  //
  // Retain rule is role-aware (all entries sharing an id are the same
  // underlying turn, so the role is unambiguous):
  //   - ASSISTANT (and any non-user): keep the LAST occurrence. The live
  //     streaming copy (appended last) wins over an earlier promoted
  //     snapshot, and a re-promoted local turn wins over its stale copy.
  //   - USER: keep the FIRST occurrence. When the detail endpoint stamps the
  //     persisted in-flight user turn with the broadcast id, that persisted
  //     copy is emitted first, in its correct position before any partial
  //     assistant reply; a same-id optimistic/synthesized copy is appended
  //     later (and, for the sender, survives a mid-turn `awaiting_persist`
  //     refetch). Keeping the persisted copy preserves ordering — otherwise
  //     the prompt would render after its own streaming reply.
  // Real turns always have distinct ids (liveMessage.id is minted fresh per
  // prompt cycle, DB turn ids are unique), so a normal multi-turn timeline
  // has no collisions and is returned untouched.
  //
  // The key includes the role, not just the id, so the merge only ever
  // collapses entries that are genuinely the same turn (same id AND role).
  // Should two DIFFERENT-role turns ever share an id — only reachable via a
  // client id that collided into another namespace — they are kept separately
  // (a recoverable visible duplicate) instead of one silently overwriting the
  // other, which could hide a user prompt.
  // Runs for every timeline entry on every streaming token, so avoid
  // `JSON.stringify`. `role` is a fixed enum with no spaces, so the first space
  // unambiguously splits role from id — a collision-free, far cheaper key.
  const retainKey = (turn: MessageTurn) => `${turn.role} ${turn.id}`
  const retainIndexByKey = new Map<string, number>()
  result.forEach((entry, i) => {
    const key = retainKey(entry.turn)
    const existing = retainIndexByKey.get(key)
    // First sighting always records; later sightings overwrite only for
    // non-user turns (keep-last). User turns keep their first index.
    if (existing === undefined || entry.turn.role !== "user") {
      retainIndexByKey.set(key, i)
    }
  })
  const deduped =
    retainIndexByKey.size === result.length
      ? result
      : result.filter(
          (entry, i) => retainIndexByKey.get(retainKey(entry.turn)) === i
        )

  timelineCache.set(session, deduped)
  return deduped
}

export const useConversationRuntimeStore = create<ConversationRuntimeStore>()((
  set,
  get
) => {
  const earlierLoads = new Map<
    number,
    { generation: number; refresh?: { preserveLive?: boolean } }
  >()
  const dispatch = (action: Action): void => {
    set((state) => reducer(state, action))
  }

  const fetchDetail = (conversationId: number): void => {
    const session = get().byConversationId.get(conversationId)
    if (session?.detail || session?.detailLoading) return
    const fetchId = session?.dbConversationId ?? conversationId
    if (!Number.isFinite(fetchId) || fetchId <= 0) return

    const generation = bumpFetchGeneration(conversationId)
    dispatch({ type: "FETCH_DETAIL_START", conversationId })
    // 首次读取用于确定历史范围。请求期间到达的实时消息仍由当前会话持有。
    const acceptDetail = (detail: DbConversationDetail) => {
      if (!isLatestGeneration(conversationId, generation)) return
      dispatch({
        type: "FETCH_DETAIL_SUCCESS",
        conversationId,
        detail,
        preserveLive: true,
      })
    }
    getFolderConversation(fetchId, undefined, fetchId !== conversationId)
      .then((detail) => {
        if (!isLatestGeneration(conversationId, generation)) return
        acceptDetail(detail)
        if (!detail.history_stale) return
        getFolderConversation(fetchId, undefined, true)
          .then(acceptDetail)
          .catch(() => {})
      })
      .catch((error: unknown) => {
        if (!isLatestGeneration(conversationId, generation)) return
        dispatch({
          type: "FETCH_DETAIL_ERROR",
          conversationId,
          error: toErrorMessage(error),
        })
      })
  }

  const refetchDetail = (
    conversationId: number,
    options?: { preserveLive?: boolean }
  ): void => {
    const earlier = earlierLoads.get(conversationId)
    if (earlier && isLatestGeneration(conversationId, earlier.generation)) {
      earlier.refresh = {
        preserveLive: earlier.refresh?.preserveLive || options?.preserveLive,
      }
      return
    }
    const fetchId =
      get().byConversationId.get(conversationId)?.dbConversationId ??
      conversationId
    const generation = bumpFetchGeneration(conversationId)
    dispatch({ type: "FETCH_DETAIL_START", conversationId })
    getFolderConversation(fetchId, undefined, true)
      .then((detail) => {
        if (!isLatestGeneration(conversationId, generation)) return
        dispatch({
          type: "FETCH_DETAIL_SUCCESS",
          conversationId,
          detail,
          preserveLive: options?.preserveLive ?? false,
        })
      })
      .catch((error: unknown) => {
        if (!isLatestGeneration(conversationId, generation)) return
        dispatch({
          type: "FETCH_DETAIL_ERROR",
          conversationId,
          error: toErrorMessage(error),
        })
      })
  }

  const loadEarlierHistory = (conversationId: number): void => {
    const session = get().byConversationId.get(conversationId)
    const before = session?.detail?.history_start ?? 0
    if (!session?.detail || before <= 0 || session.detailLoading) return
    const fetchId = session.dbConversationId ?? conversationId
    dispatch({ type: "FETCH_DETAIL_START", conversationId })
    const generation = bumpFetchGeneration(conversationId)
    const earlier = {
      generation,
      refresh: undefined as { preserveLive?: boolean } | undefined,
    }
    earlierLoads.set(conversationId, earlier)
    getFolderConversation(fetchId, before)
      .then((detail) => {
        if (!isLatestGeneration(conversationId, generation)) return
        // 翻页延续已打开的正文快照；尾页更新不应阻塞历史阅读或重解析全文。
        dispatch({
          type: "PREPEND_HISTORY_SUCCESS",
          conversationId,
          detail,
        })
      })
      .catch((error: unknown) => {
        if (!isLatestGeneration(conversationId, generation)) return
        console.warn("[conversation-history] earlier page failed", {
          conversationId: fetchId,
          before,
          error: toErrorMessage(error),
        })
        dispatch({
          type: "FETCH_DETAIL_ERROR",
          conversationId,
          error: toErrorMessage(error),
        })
      })
      .finally(() => {
        if (earlierLoads.get(conversationId) === earlier)
          earlierLoads.delete(conversationId)
        if (earlier.refresh && isLatestGeneration(conversationId, generation))
          refetchDetail(conversationId, earlier.refresh)
      })
  }

  const syncTurnMetadata = (
    dbConversationId: number,
    runtimeConversationId?: number
  ): (() => void) => {
    const runtimeId = runtimeConversationId ?? dbConversationId
    const transport = getTransport()
    const moneyEpoch = consumptionEpoch()
    let isCodex =
      get().byConversationId.get(runtimeId)?.detail?.summary.agent_type ===
      "codex"
    let cancelled = false
    let timerId: ReturnType<typeof setTimeout> | null = null
    const isCurrent = () =>
      !cancelled &&
      transport === getTransport() &&
      moneyEpoch === consumptionEpoch()

    const trySync = (attempt: number) => {
      const delay = metadataRefreshDelay(attempt, isCodex)
      timerId = setTimeout(() => {
        if (!isCurrent()) return
        const session = get().byConversationId.get(runtimeId)
        if (!session || session.localTurns.length === 0) return
        if (session.syncState === "awaiting_persist") return

        getFolderConversation(dbConversationId, undefined, true)
          .then((parsed) => {
            if (!isCurrent()) return
            const cur = get().byConversationId.get(runtimeId)
            if (!cur || cur.localTurns.length === 0) return
            if (cur.syncState === "awaiting_persist") return
            isCodex = parsed.summary.agent_type === "codex"

            const localAssistantIndices: number[] = []
            for (let i = 0; i < cur.localTurns.length; i++) {
              if (cur.localTurns[i].role === "assistant") {
                localAssistantIndices.push(i)
              }
            }

            const parsedAssistantTurns = parsed.turns.filter(
              (t) => t.role === "assistant"
            )
            const patches = computeTurnMetadataPatches({
              localAssistantIndices,
              parsedAssistantTurns,
              persistedAssistantCount: cur.historyAssistantBaseline ?? 0,
              parsedAssistantTurnsBefore: parsed.history_assistant_turns_before,
            })
            const promptModels = new Map(
              parsed.turns.flatMap((turn) =>
                turn.role === "user" && turn.model
                  ? [[turn.id, turn.model] as const]
                  : []
              )
            )
            cur.localTurns.forEach((turn, index) => {
              const model =
                turn.role === "user" && !turn.model && promptModels.get(turn.id)
              if (model) patches.push({ index, model })
            })
            for (const index of localAssistantIndices) {
              const messageId = resolveForkMessageId(
                cur.localTurns[index],
                parsedAssistantTurns
              )
              if (!messageId) continue
              const patch = patches.find((patch) => patch.index === index)
              if (patch) patch.fork_message_id = messageId
              else patches.push({ index, fork_message_id: messageId })
            }

            if (patches.length > 0 || parsed.session_stats) {
              dispatch({
                type: "PATCH_TURN_METADATA",
                conversationId: runtimeId,
                turnPatches: patches,
                sessionStats: parsed.session_stats,
              })
            }

            const lastLocalAssistantIndex =
              localAssistantIndices[localAssistantIndices.length - 1]
            const latestCoverage = patches.find(
              (patch) => patch.index === lastLocalAssistantIndex
            )
            if (
              lastLocalAssistantIndex !== undefined &&
              latestCoverage?.usage?.confirmed_points?.state !== "confirmed" &&
              attempt < (isCodex ? USAGE_RETRY_DELAYS_MS.length : 1)
            ) {
              trySync(attempt + 1)
            }
          })
          .catch((error: unknown) => {
            if (!isCurrent()) return
            if (attempt === 0) {
              console.warn("[conversation-usage] metadata refresh failed", {
                conversationId: dbConversationId,
                error,
              })
            }
            if (attempt < (isCodex ? USAGE_RETRY_DELAYS_MS.length : 1))
              trySync(attempt + 1)
          })
      }, delay)
    }

    trySync(0)

    return () => {
      cancelled = true
      if (timerId) clearTimeout(timerId)
    }
  }

  const actions: RuntimeActions = {
    loadEarlierHistory,
    fetchDetail,
    refetchDetail,
    syncTurnMetadata,
    completeTurn: (conversationId, liveMessage) =>
      dispatch({ type: "COMPLETE_TURN", conversationId, liveMessage }),
    appendOptimisticTurn: (conversationId, turn, turnToken) =>
      dispatch({
        type: "APPEND_OPTIMISTIC_TURN",
        conversationId,
        turn,
        turnToken,
      }),
    removeOptimisticTurn: (conversationId, id) =>
      dispatch({ type: "REMOVE_OPTIMISTIC_TURN", conversationId, id }),
    appendViewerUserTurn: (conversationId, turn) =>
      dispatch({ type: "APPEND_VIEWER_USER_TURN", conversationId, turn }),
    applyBackgroundActivity: (conversationId, turns, watermark) =>
      dispatch({
        type: "APPLY_BACKGROUND_ACTIVITY",
        conversationId,
        turns,
        watermark,
      }),
    resolveBackgroundTask: (conversationId, settlement) =>
      dispatch({
        type: "RESOLVE_BACKGROUND_TASK",
        conversationId,
        settlement,
      }),
    setLiveMessage: (conversationId, liveMessage, isLive) =>
      dispatch({
        type: "SET_LIVE_MESSAGE",
        conversationId,
        liveMessage,
        isLive,
      }),
    setExternalId: (conversationId, externalId) =>
      dispatch({ type: "SET_EXTERNAL_ID", conversationId, externalId }),
    setDbConversationId: (conversationId, dbConversationId) =>
      dispatch({
        type: "SET_DB_CONVERSATION_ID",
        conversationId,
        dbConversationId,
      }),
    setSyncState: (conversationId, syncState) =>
      dispatch({ type: "SET_SYNC_STATE", conversationId, syncState }),
    migrateConversation: (fromConversationId, toConversationId) =>
      dispatch({
        type: "MIGRATE_CONVERSATION",
        fromConversationId,
        toConversationId,
      }),
    setPendingCleanup: (conversationId, pendingCleanup) =>
      dispatch({ type: "SET_PENDING_CLEANUP", conversationId, pendingCleanup }),
    setAcpLoadError: (conversationId, error) =>
      dispatch({ type: "SET_ACP_LOAD_ERROR", conversationId, error }),
    setLiveOwnsActiveTurn: (conversationId, value, kickoffText) =>
      dispatch({
        type: "SET_LIVE_OWNS_ACTIVE_TURN",
        conversationId,
        value,
        kickoffText,
      }),
    evictConversationContent: (conversationId) => {
      bumpFetchGeneration(conversationId)
      dispatch({ type: "EVICT_CONVERSATION_CONTENT", conversationId })
    },
    removeConversation: (conversationId) => {
      // Invalidate any outstanding fetch for this conversation so a
      // late-arriving response can't resurrect the session with stale
      // detail. See `fetchGeneration` above.
      bumpFetchGeneration(conversationId)
      dispatch({ type: "REMOVE_CONVERSATION", conversationId })
    },
    reset: () => dispatch({ type: "RESET" }),
  }

  return {
    byConversationId: new Map<number, ConversationRuntimeSession>(),
    conversationIdByExternalId: new Map<string, number>(),
    actions,
  }
})

// ─── Read helpers ────────────────────────────────────────────────────────
// Callbacks/effects read fresh state through `getState()` (no subscription);
// components subscribe via `useConversationRuntimeStore(selector)` instead.

/** Current runtime session for a conversation, or null. */
export function getRuntimeSession(
  conversationId: number
): ConversationRuntimeSession | null {
  return (
    useConversationRuntimeStore
      .getState()
      .byConversationId.get(conversationId) ?? null
  )
}

/** Resolve a runtime conversation id from an agent's external session id. */
export function getConversationIdByExternalIdFromStore(
  externalId: string
): number | null {
  return (
    useConversationRuntimeStore
      .getState()
      .conversationIdByExternalId.get(externalId) ?? null
  )
}

/** Derived render timeline for a conversation (reads current state). */
export function getTimelineTurns(
  conversationId: number
): ConversationTimelineTurn[] {
  return computeTimeline(useConversationRuntimeStore.getState(), conversationId)
}

/**
 * State-taking timeline selector for `useConversationRuntimeStore(...)`. Returns
 * a reference-stable array across unrelated dispatches (memoized per session
 * object), so a subscribing component re-renders only when its own conversation
 * changes.
 */
export function selectTimelineTurns(
  state: ConversationRuntimeState,
  conversationId: number
): ConversationTimelineTurn[] {
  return computeTimeline(state, conversationId)
}

/** Stable action bundle — reference never changes (reducer merges only the
 *  state slices, never `actions`), so consumers re-render zero times. */
export function useConversationRuntimeActions(): RuntimeActions {
  return useConversationRuntimeStore((s) => s.actions)
}

/** 账户改变时仅撤回金额，并使旧身份下的异步读取失效；保留全部对话正文。 */
export function clearConversationConsumption(): void {
  advanceConsumptionEpoch()
  for (const id of useConversationRuntimeStore
    .getState()
    .byConversationId.keys())
    bumpFetchGeneration(id)
  useConversationRuntimeStore.setState((state) => ({
    byConversationId: new Map(
      [...state.byConversationId].map(([id, session]) => [
        id,
        clearSessionConsumption(session),
      ])
    ),
  }))
}

/**
 * Reset store state + module-level caches to a clean slate. Used by tests, and
 * by the backend-scoped reset registry if a realm's backend identity ever
 * changes (an invariant-violating transition that does not occur today — see
 * `RemoteConnectionGate`). In normal operation the store lives for the window's
 * lifetime and is never reset.
 */
export function resetConversationRuntimeStore(): void {
  // NOTE: clearing (vs. epoch-bumping) means a pre-reset in-flight fetch could
  // re-match a post-reset generation and commit stale detail. Harmless today —
  // the only production caller (the backend-identity guard) never fires and tests
  // have no concurrent fetches — but a real in-place backend switch would need a
  // backend epoch here. See `RemoteConnectionGate`.
  fetchGeneration.clear()
  timelineCache = new WeakMap()
  useConversationRuntimeStore.setState({
    byConversationId: new Map(),
    conversationIdByExternalId: new Map(),
  })
}

// Reset this backend-scoped store on any (currently-unreachable) in-realm
// backend switch. See `backend-scoped-store-reset.ts`.
registerBackendScopedStoreReset(resetConversationRuntimeStore)
