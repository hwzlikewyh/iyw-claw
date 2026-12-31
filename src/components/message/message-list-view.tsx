"use client"

import "./conversation-presentation.css"
import { DirectChatIntro } from "@/components/bot-groups/direct-input"
import { useProjectChat } from "@/components/workbench/apps/project-chat"
import { EditSentMessage, type EditablePrompt } from "./edit-sent-message"
import {
  ConversationBotTurn,
  mergeBotThread,
  useBotThreadItems,
  type ConversationBotItem,
} from "@/components/bot-groups/conversation-bot-thread"

import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
  type ReactNode,
} from "react"
import {
  selectTimelineTurns,
  useConversationRuntimeActions,
  useConversationRuntimeStore,
  type ConversationTimelineTurn,
} from "@/stores/conversation-runtime-store"
import { useAgentInputDelivery } from "@/components/chat/agent-input-delivery-context"
import { buildOptimisticUserTurnFromDraft } from "@/lib/prompt-draft"
import type { QueuedMessage } from "@/hooks/use-message-queue"
import { ContentPartsRenderer } from "./content-parts-renderer"
import { createMessageGroupCache } from "@/lib/message-group-cache"
import { ShareMessageSelection } from "@/components/share/share-message-selection"
import { BackgroundTaskStatusScope } from "./background-task-status-context"
import {
  createMessageTurnAdapter,
  groupGoalRuns,
  mergeAdjacentToolGroups,
  mergeAdjacentDelegationStatusGroups,
  mergeAdjacentBackgroundTaskGroups,
  type AdaptedContentPart,
  type AdaptedMessage,
  type MessageTurnAdapter,
  type UserImageDisplay,
  type UserResourceDisplay,
} from "@/lib/adapters/ai-elements-adapter"
import { TurnStats } from "./turn-stats"
import { addUsagePoints } from "@/lib/usage-points"
import { mergeConfirmedPoints } from "@/lib/point-decimal"
import { MessageOutputStats } from "./message-output-stats"
import {
  getMessageOutputMetrics,
  getResponseCharacterCount,
  mergeToolCallIds,
} from "./message-output-metrics"
import { resolveTurnDuration, sumTurnDurations } from "@/lib/turn-duration"
import {
  recordedTurnCompletion,
  type TurnCompletion,
} from "@/lib/turn-completion"
import { LiveTurnStats } from "./live-turn-stats"
import { UserResourceLinks } from "./user-resource-links"
import { MessageTimestamp } from "./message-timestamp"
import { useSessionStats } from "@/contexts/session-stats-context"
import { normalizeToolName } from "@/lib/tool-call-normalization"
import { isDelegateToAgentToolName } from "@/lib/delegation-card"
import type { DelegationCardSource } from "@/hooks/use-delegation-card-model"
import { MessageThread } from "@/components/ai-elements/message-thread"
import { Message, MessageContent } from "@/components/ai-elements/message"
import {
  AlertCircle,
  ChevronDown,
  ChevronRight,
  Info,
  Loader2,
  Plus,
  RefreshCw,
  TextQuote,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import { useTranslations } from "next-intl"
import type {
  AgentInputItem,
  AgentType,
  ConnectionStatus,
  MessageTurn,
  PromptDraft,
  SessionConfigOptionInfo,
  SessionStats,
} from "@/lib/types"
import type { GatewayModel } from "@/lib/gateway-model-parser"
import { MessageCopyAction } from "./message-copy-action"
import { isModelConfigOption } from "@/lib/model-config-groups"
import { VirtualizedMessageThread } from "@/components/message/virtualized-message-thread"
import { ConversationHistoryControls } from "./conversation-history-controls"
import type { MessageScrollPosition } from "@/components/message/virtualized-message-thread"
import { SubAgentDelegationsPopover } from "@/components/message/sub-agent-delegations-popover"
import {
  ConversationMessageNav,
  type MessageNavEntry,
} from "@/components/message/conversation-message-nav"
import { WorkspaceFilesDialog } from "@/components/message/workspace-files-dialog"
import { TaskArtifactsDialog } from "@/components/message/task-artifacts-dialog"
import type { MessageScrollContextValue } from "@/components/message/message-scroll-context"
import { unescapeComposerText } from "@/lib/composer-copy-text"
import { resolveArtifactConversationId } from "@/lib/artifact-conversation-id"
import { useStickToBottomContext } from "use-stick-to-bottom"
import { UserMemoryMessageActions } from "@/components/message/user-memory-message-actions"
import { CurrentReplyArtifacts } from "@/components/message/current-reply-artifacts"
import { useAgentModelCatalog } from "@/components/message/use-agent-model-catalog"
import { AssistantTurnContent } from "@/components/message/assistant-turn-content"
import { AgentInputDelivery } from "./agent-input-delivery"
import { ConversationProgressButton } from "./conversation-progress-button"
import { PendingReplyIndicator as PendingTypingIndicator } from "./pending-reply-indicator"
import { useConversationDisplayPreferences } from "@/contexts/conversation-display-context"
import type { ForkTarget } from "@/lib/api"
import type { ReplyAnchor, SideQuestionEntry } from "@/lib/side-question"
import {
  bindReplySource,
  placeVerifications,
  replyFingerprint,
} from "@/lib/reply-verification"
import { ReplyVerifications } from "./reply-verifications"
import { promptText, resolveEditHistory } from "./edit-history-target"
import type { ConversationDisplayMode } from "@/lib/conversation-display-preferences"
import {
  CompletionEntrance,
  MessageEntrance,
} from "@/components/message/message-entrance"

import { UiActionsProvider } from "@/components/intelligent-ui/actions"

const replyTextKeys = new WeakMap<ResolvedMessageGroup, string>()
const noChecks: SideQuestionEntry[] = []
const noQueuedMessages: QueuedMessage[] = []
const noAgentInputs: AgentInputItem[] = []

function pendingInputTimelineTurn(turn: MessageTurn): ConversationTimelineTurn {
  return {
    key: `pending-input-${turn.id}`,
    turn,
    phase: "optimistic",
    pendingInput: true,
  }
}

function turnFromQueuedMessage(
  item: QueuedMessage,
  attachedResourcesFallback: string
): MessageTurn {
  const id = item.delivery === "prompt" ? `optimistic-${item.id}` : item.id
  const turn = buildOptimisticUserTurnFromDraft(
    item.draft,
    attachedResourcesFallback,
    id
  )
  turn.timestamp = new Date(item.queuedAt).toISOString()
  return turn
}

function turnFromAgentInput(
  item: AgentInputItem,
  attachedResourcesFallback: string
): MessageTurn {
  const draft: PromptDraft = {
    blocks: item.payload.blocks,
    displayText: item.payload.display_text,
  }
  const turn = buildOptimisticUserTurnFromDraft(
    draft,
    attachedResourcesFallback,
    item.id
  )
  turn.timestamp = item.created_at
  return turn
}

function appendPendingInputTurns(
  timeline: ConversationTimelineTurn[],
  localQueue: QueuedMessage[],
  agentInputs: AgentInputItem[],
  attachedResourcesFallback: string
): ConversationTimelineTurn[] {
  if (localQueue.length === 0 && agentInputs.length === 0) return timeline
  const seenIds = new Set(timeline.map((entry) => entry.turn.id))
  const pending: ConversationTimelineTurn[] = []
  for (const item of agentInputs) {
    if (item.status === "failed") continue
    if (seenIds.has(item.id)) continue
    seenIds.add(item.id)
    pending.push(
      pendingInputTimelineTurn(
        turnFromAgentInput(item, attachedResourcesFallback)
      )
    )
  }
  for (const item of localQueue) {
    if (item.blocked) continue
    const turn = turnFromQueuedMessage(item, attachedResourcesFallback)
    if (seenIds.has(turn.id)) continue
    seenIds.add(turn.id)
    pending.push(pendingInputTimelineTurn(turn))
  }
  pending.sort(
    (left, right) =>
      (Date.parse(left.turn.timestamp) || 0) -
      (Date.parse(right.turn.timestamp) || 0)
  )
  return [...timeline, ...pending]
}

interface MessageListViewProps {
  verificationEntries?: SideQuestionEntry[]
  onUiAsk?: (text: string) => void | Promise<void>
  activityContextKey?: string
  conversationId: number
  /** Persisted DB ID used only for task-artifact queries. */
  artifactConversationId?: number | null
  agentType: AgentType
  modelName?: string | null
  modelOptions?: SessionConfigOptionInfo[]
  connStatus?: ConnectionStatus | null
  isActive?: boolean
  sendSignal?: number
  sessionStats?: SessionStats | null
  detailLoading?: boolean
  detailError?: string | null
  /**
   * Set when the agent rejected `session/load` non-recoverably (e.g. the
   * historical session_id was deleted). Takes precedence over `detailError`
   * AND the renderable-content gate: even when the local DB has the full
   * message history, the user must explicitly retry, start over, or continue
   * from a visible-context recap since the agent can't continue this thread.
   */
  acpLoadError?: string | null
  hideEmptyState?: boolean
  onReload?: () => void
  onNewSession?: () => void
  onContinueWithContext?: () => void
  continueWithContextLoading?: boolean
  onCancel?: () => void
  isAwaitingUserInput?: boolean
  /**
   * Renders the per-conversation message navigator rail. Enabled in the main
   * conversation view; disabled in compact embeds (e.g. the sub-agent dialog).
   */
  showMessageNav?: boolean
  /** Keep host-memory actions out of compact sub-agent transcript embeds. */
  enableUserMemoryActions?: boolean
  /** Status appended to the live turn row while the agent is streaming. */
  liveTrailingStatus?: ReactNode
  /** Fallback status row used when there is no live turn row. */
  standaloneStatus?: ReactNode
  scrollPositionRef?: RefObject<MessageScrollPosition | null>
  /** null 表示最新位置的完整会话操作，其余参数指向已保存的消息终点。 */
  editMessage?: (target: ForkTarget) => Promise<boolean>
  editDisabled?: boolean
  sessionActions?: (target: ForkTarget | null) => ReactNode
}

interface ResolvedMessageGroup {
  completion: TurnCompletion | null
  id: string
  sourceMessageIDs: string[]
  forkTarget?: ForkTarget
  role: "user" | "assistant" | "system"
  timestamp: string
  parts: AdaptedContentPart[]
  resources: UserResourceDisplay[]
  images: UserImageDisplay[]
  outputCharacters: number
  toolCallIds: string[] | null
  usage?: import("@/lib/types").TurnUsage | null
  duration_ms?: number | null
  model?: string | null
  models?: string[]
  /**
   * Wall-clock completion time supplied by the Rust parser. For merged
   * sub-turns this reflects the last sub-turn's completion (inherited
   * automatically via `{ ...last.group }`), not first-start + accumulated
   * duration.
   */
  completed_at?: string | null
}

type ThreadRenderItem = NativeThreadItem | ConversationBotItem
type NativeThreadItem =
  | {
      key: string
      kind: "turn"
      group: ResolvedMessageGroup
      phase: "persisted" | "optimistic" | "streaming"
      showStats: boolean
      isRoleTransition: boolean
      previousUserIndex: number | null
      promptModel?: string | null
      promptText?: string
      durationMs?: number | null
    }
  | {
      key: string
      kind: "typing"
      sourceId: string
    }

// Module-scope so the reference is stable across renders — lets the memoized
// VirtualizedMessageThread bail out when `items` is unchanged.
const getThreadItemKey = (item: ThreadRenderItem) => item.key

// Stable empty reference so delegation consumers can bail out when there are no
// sub-agent calls in the last reply.
const EMPTY_DELEGATIONS: DelegationCardSource[] = []

// Stable empty reference so the navigator memo / equality checks don't churn
// when a conversation has no user messages.
const EMPTY_NAV_ENTRIES: MessageNavEntry[] = []
const MESSAGE_NAV_PREVIEW_LENGTH = 400

// Collect the `delegate_to_agent` tool calls within a turn's adapted parts,
// recursing through tool-groups and goal-runs (a delegate call is normally a
// standalone part — `isAgentLikeToolName` keeps it out of tool-groups — but we
// scan nested containers defensively so a delegation is never missed).
function collectDelegationSources(
  parts: AdaptedContentPart[],
  out: DelegationCardSource[]
): void {
  for (const part of parts) {
    if (part.type === "tool-call") {
      if (
        part.toolCallId &&
        isDelegateToAgentToolName(normalizeToolName(part.toolName))
      ) {
        out.push({
          parentToolUseId: part.toolCallId,
          input: part.input ?? null,
          output: part.output ?? null,
          errorText: part.errorText ?? null,
          state: part.state,
          meta: part.meta ?? null,
        })
      }
    } else if (part.type === "tool-group") {
      collectDelegationSources(part.items, out)
    } else if (part.type === "goal-run") {
      collectDelegationSources(part.items, out)
    }
  }
}

function extractDelegationSources(
  parts: AdaptedContentPart[]
): DelegationCardSource[] {
  const out: DelegationCardSource[] = []
  collectDelegationSources(parts, out)
  return out
}

const CollapsibleSystemMessage = memo(function CollapsibleSystemMessage({
  group,
}: {
  group: ResolvedMessageGroup
}) {
  const [expanded, setExpanded] = useState(false)
  const t = useTranslations("Folder.chat.messageList")

  return (
    <div className="border rounded-md text-sm border-yellow-500/30 bg-yellow-500/5">
      <button
        onClick={() => setExpanded(!expanded)}
        className="flex items-center gap-2 w-full px-3 py-2.5 text-left hover:bg-yellow-500/10 transition-colors"
      >
        {expanded ? (
          <ChevronDown className="h-3.5 w-3.5 shrink-0 text-yellow-600 dark:text-yellow-500" />
        ) : (
          <ChevronRight className="h-3.5 w-3.5 shrink-0 text-yellow-600 dark:text-yellow-500" />
        )}
        <Info className="h-3.5 w-3.5 shrink-0 text-yellow-600 dark:text-yellow-500" />
        <span className="font-medium text-yellow-700 dark:text-yellow-400">
          {t("systemMessage")}
        </span>
        <MessageTimestamp
          timestamp={group.timestamp}
          className="ms-auto self-center"
        />
      </button>
      {expanded && (
        <div className="px-3 pb-3 border-t border-yellow-500/20">
          <div className="text-sm text-muted-foreground mt-2.5 max-h-96 overflow-auto">
            <ContentPartsRenderer parts={group.parts} role={group.role} />
          </div>
        </div>
      )}
    </div>
  )
})

function extractTextFromParts(parts: AdaptedContentPart[]): string {
  return parts
    .flatMap((p): string[] => {
      if (p.type === "text") return [p.text]
      if (p.type === "goal-run") return [extractTextFromParts(p.items)]
      return []
    })
    .filter((text) => text.length > 0)
    .join("\n")
}

type AssistantTurnItem = Extract<ThreadRenderItem, { kind: "turn" }>

function isEmptyTurnItem(item: ThreadRenderItem): boolean {
  if (item.kind !== "turn") return false
  const g = item.group
  if (g.parts.length > 0) return false
  if (g.resources.length > 0) return false
  if (g.images.length > 0) return false
  return true
}

/**
 * Collapse runs of consecutive assistant turn render items into a single
 * synthetic turn so tool-groups straddling a turn boundary fold into one
 * collapsible. Empty (no-content) turn items are treated as transparent and
 * do not break the run — that handles cases where parsers leave empty
 * placeholder turns between tool exchanges.
 */
function mergeConsecutiveAssistantTurns(
  items: ThreadRenderItem[],
  cache: ReturnType<typeof createMessageGroupCache<ResolvedMessageGroup>>
): ThreadRenderItem[] {
  const result: ThreadRenderItem[] = []
  const skipped: ThreadRenderItem[] = []
  let buffer: AssistantTurnItem[] = []

  const flush = () => {
    if (buffer.length === 0) {
      // Drain any skipped (empty) items collected since last flush
      for (const s of skipped) result.push(s)
      skipped.length = 0
      return
    }

    const groups = buffer.map((item) => item.group)
    const streaming = buffer.some((item) => item.phase === "streaming")
    const cached = cache.get(groups, streaming)
    if (cached) {
      result.push({
        ...buffer[buffer.length - 1],
        key: buffer[0].key,
        group: cached,
      })
    } else if (buffer.length === 1) {
      result.push(buffer[0])
    } else {
      const allParts = buffer.flatMap((it) => it.group.parts)
      // A goal run straddling these merged sub-turns is still live only if the
      // final sub-turn is streaming; once it settles (stop / turn end / reload)
      // the unfinished-run shimmer must stop. Mirror groupGoalRuns' per-turn
      // isStreaming gate at the merge layer.
      const mergedStreaming = buffer.some((it) => it.phase === "streaming")
      // Fold tool-groups straddling the turn boundary, then collapse runs of
      // single-poll delegation-status and background-task groups (each polling
      // round is its own turn) into one merged card.
      const mergedParts = groupGoalRuns(
        mergeAdjacentBackgroundTaskGroups(
          mergeAdjacentDelegationStatusGroups(mergeAdjacentToolGroups(allParts))
        ),
        mergedStreaming
      )
      const last = buffer[buffer.length - 1]
      const first = buffer[0]

      // Aggregate stats across the merged sub-turns so the post-stream
      // stats row reflects the whole assistant response, not just the
      // last sub-turn. Without this, multi-turn agents (Task tool, codex
      // agent loops, etc.) would visibly under-report tokens.
      let mergedUsage: import("@/lib/types").TurnUsage | null = null
      const mergedDuration = sumTurnDurations(buffer.map((item) => item.group))
      const seenModels = new Set<string>()
      const mergedModels: string[] = []
      for (const it of buffer) {
        const u = it.group.usage
        if (u) {
          if (!mergedUsage) {
            mergedUsage = { ...u }
          } else {
            mergedUsage.estimated_points = addUsagePoints(mergedUsage, u)
            mergedUsage.confirmed_points = mergeConfirmedPoints(
              mergedUsage.confirmed_points,
              u.confirmed_points
            )
            mergedUsage.input_tokens += u.input_tokens
            mergedUsage.output_tokens += u.output_tokens
            mergedUsage.cache_creation_input_tokens +=
              u.cache_creation_input_tokens
            mergedUsage.cache_read_input_tokens += u.cache_read_input_tokens
          }
        }
        if (it.group.model && !seenModels.has(it.group.model)) {
          seenModels.add(it.group.model)
          mergedModels.push(it.group.model)
        }
      }

      result.push({
        ...last,
        key: first.key,
        group: {
          ...last.group,
          id: first.group.id,
          sourceMessageIDs: buffer.flatMap(
            (item) => item.group.sourceMessageIDs
          ),
          forkTarget: [...buffer]
            .reverse()
            .find((item) => item.group.forkTarget)?.group.forkTarget,
          parts: mergedParts,
          outputCharacters: getResponseCharacterCount(mergedParts),
          toolCallIds: mergeToolCallIds(buffer.map((item) => item.group)),
          usage: mergedUsage,
          duration_ms: mergedDuration,
          model: mergedModels[0] ?? last.group.model,
          models: mergedModels.length > 1 ? mergedModels : undefined,
        },
      })
      const merged = result[result.length - 1]
      if (merged.kind === "turn") cache.set(groups, streaming, merged.group)
    }

    // Drop any empty items that were collapsed inside the run
    skipped.length = 0
    buffer = []
  }

  for (const item of items) {
    if (item.kind === "turn" && item.group.role === "assistant") {
      // Flush any leading skipped (empty non-assistant) items before starting
      // a fresh assistant run. This keeps non-assistant placeholders in their
      // original relative order when no merging happens.
      if (buffer.length === 0) {
        for (const s of skipped) result.push(s)
        skipped.length = 0
      }
      buffer.push(item)
      continue
    }

    if (buffer.length > 0 && isEmptyTurnItem(item)) {
      // Transparent: don't break the run, but track in case we end up not
      // merging (single-buffer case still drops them as they're invisible).
      skipped.push(item)
      continue
    }

    flush()
    result.push(item)
  }
  flush()

  return result
}

const UserMessageCopyButton = memo(function UserMessageCopyButton({
  parts,
  imageNames,
}: {
  parts: AdaptedContentPart[]
  imageNames: string[]
}) {
  const text = [
    unescapeComposerText(extractTextFromParts(parts)),
    ...imageNames,
  ]
    .filter(Boolean)
    .join("\n")
  return (
    <MessageCopyAction
      text={text}
      className="self-end transition-opacity group-hover/user-msg:opacity-100 focus-visible:opacity-100 sm:[@media(hover:hover)]:opacity-0"
    />
  )
})

const HistoricalMessageGroup = memo(function HistoricalMessageGroup({
  group,
  checkAnchor,
  completion = group.completion,
  durationMs,
  liveMessage,
  conversationId,
  artifactConversationId,
  agentType,
  modelOptions,
  gatewayModels,
  promptModel,
  enableUserMemoryActions,
  promptText,
  dimmed = false,
  showStats = true,
  previousUserIndex = null,
  isResponseComplete = true,
  isStreaming = false,
  showCurrentReplyArtifacts = false,
  animationEnabled = false,
  conversationDisplayMode,
  collapseCompletedTurn,
  autoOpenErrors,
  isLatest = false,
  actions,
  editAction,
}: {
  group: ResolvedMessageGroup
  checkAnchor?: ReplyAnchor
  completion?: TurnCompletion | null
  durationMs?: number | null
  liveMessage?: import("@/contexts/acp-connections-context").LiveMessage | null
  conversationId: number
  artifactConversationId: number | null
  agentType: AgentType
  modelOptions?: SessionConfigOptionInfo[]
  gatewayModels: GatewayModel[]
  promptModel?: string | null
  enableUserMemoryActions: boolean
  dimmed?: boolean
  showStats?: boolean
  previousUserIndex?: number | null
  promptText?: string
  isResponseComplete?: boolean
  isStreaming?: boolean
  showCurrentReplyArtifacts?: boolean
  animationEnabled?: boolean
  conversationDisplayMode: ConversationDisplayMode
  collapseCompletedTurn: boolean
  autoOpenErrors: boolean
  isLatest?: boolean
  actions?: ReactNode
  editAction?: ReactNode
}) {
  const sourceRef = useCallback(
    (element: HTMLDivElement | null) =>
      element && checkAnchor
        ? bindReplySource(element, checkAnchor)
        : undefined,
    [checkAnchor]
  )
  if (group.role === "system") {
    return <CollapsibleSystemMessage group={group} />
  }

  const userText =
    group.role === "user"
      ? unescapeComposerText(extractTextFromParts(group.parts))
      : ""

  return (
    <ShareMessageSelection
      messageIDs={group.sourceMessageIDs}
      role={group.role}
      className={dimmed ? "opacity-70" : undefined}
    >
      <Message from={group.role}>
        {group.role === "user" ? (
          <div className="group/user-msg flex w-fit ml-auto max-w-full items-start gap-1">
            <UserMessageCopyButton
              parts={group.parts}
              imageNames={group.images.map((image) => image.name)}
            />
            {enableUserMemoryActions && (
              <UserMemoryMessageActions
                rememberOnly
                content={userText}
                agentType={agentType}
              />
            )}
            {editAction}
            <MessageContent>
              <ContentPartsRenderer
                parts={group.parts}
                role={group.role}
                conversationId={artifactConversationId ?? conversationId}
                entranceKey={`${conversationId}:${group.id}`}
                animationEnabled={animationEnabled}
              />
            </MessageContent>
          </div>
        ) : (
          <MessageContent className="overflow-visible">
            <div ref={sourceRef}>
              <AssistantTurnContent
                agentType={agentType}
                parts={group.parts}
                conversationId={conversationId}
                entranceKey={`${conversationId}:${group.id}`}
                animationEnabled={animationEnabled}
                isResponseComplete={isResponseComplete}
                completion={completion}
                displayMode={conversationDisplayMode}
                collapseCompletedTurn={collapseCompletedTurn}
                autoOpenErrors={autoOpenErrors}
                durationMs={durationMs ?? group.duration_ms}
                isLatest={isLatest}
              />
            </div>
          </MessageContent>
        )}
        {group.role === "user" && group.resources.length > 0 ? (
          <UserResourceLinks resources={group.resources} className="self-end" />
        ) : null}
        <MessageTimestamp
          timestamp={group.timestamp}
          pending={group.role === "assistant" && !isResponseComplete}
          align={group.role === "user" ? "end" : "start"}
        />
        {group.role === "user" && <AgentInputDelivery inputId={group.id} />}
      </Message>
      {group.role === "assistant" &&
        (showStats || showCurrentReplyArtifacts) && (
          <CompletionEntrance
            conversationId={conversationId}
            messageId={group.id}
            enabled={animationEnabled}
            complete={isResponseComplete}
          >
            {showCurrentReplyArtifacts && (
              <CurrentReplyArtifacts
                conversationId={artifactConversationId}
                messageId={group.id}
                parts={group.parts}
                isResponseComplete={isResponseComplete}
              />
            )}
            {showStats && (
              <div className="assistant-turn-footer">
                <TurnStats
                  usage={group.usage}
                  duration_ms={durationMs ?? group.duration_ms}
                  model={group.model ?? promptModel}
                  models={group.models}
                  modelOptions={modelOptions}
                  gatewayModels={gatewayModels}
                  promptModel={promptModel}
                  previousUserIndex={previousUserIndex}
                  isResponseComplete={isResponseComplete}
                  copyText={extractTextFromParts(group.parts)}
                  completedAt={group.completed_at}
                  actions={actions}
                />
                <MessageOutputStats
                  messageId={group.id}
                  conversationId={artifactConversationId}
                  agentType={agentType}
                  modelId={
                    group.model ??
                    modelOptions?.find(isModelConfigOption)?.kind
                      .current_value ??
                    null
                  }
                  promptText={promptText}
                  usage={group.usage}
                  durationMs={durationMs ?? group.duration_ms}
                  completedAt={group.completed_at}
                  liveMessage={liveMessage}
                  toolCallCount={group.toolCallIds?.length ?? null}
                  outputCharacters={group.outputCharacters}
                  isStreaming={isStreaming}
                />
              </div>
            )}
          </CompletionEntrance>
        )}
    </ShareMessageSelection>
  )
})

const AutoScrollOnSend = memo(function AutoScrollOnSend({
  signal,
}: {
  signal: number
}) {
  const { scrollToBottom } = useStickToBottomContext()
  const lastSignalRef = useRef(signal)

  useEffect(() => {
    if (signal === lastSignalRef.current) return
    lastSignalRef.current = signal

    scrollToBottom()
    const rafId = requestAnimationFrame(() => {
      scrollToBottom()
    })
    return () => {
      cancelAnimationFrame(rafId)
    }
  }, [scrollToBottom, signal])

  return null
})

export function MessageListView({
  verificationEntries,
  onUiAsk,
  activityContextKey,
  conversationId,
  artifactConversationId,
  agentType,
  modelName,
  modelOptions,
  connStatus,
  isActive = true,
  sendSignal = 0,
  sessionStats = null,
  detailLoading = false,
  detailError = null,
  acpLoadError = null,
  hideEmptyState = false,
  onReload,
  onNewSession,
  onContinueWithContext,
  continueWithContextLoading = false,
  onCancel,
  isAwaitingUserInput = false,
  showMessageNav = true,
  enableUserMemoryActions = true,
  liveTrailingStatus,
  standaloneStatus,
  scrollPositionRef,
  sessionActions,
  editMessage,
  editDisabled = false,
}: MessageListViewProps) {
  const resolvedArtifactConversationId = resolveArtifactConversationId(
    conversationId,
    artifactConversationId
  )
  const t = useTranslations("Folder.chat.messageList")
  const gatewayModels = useAgentModelCatalog(agentType)
  const projectChat = useProjectChat()
  const { mode, collapseCompletedTurn, autoOpenErrors } =
    useConversationDisplayPreferences()
  const conversationDisplayMode =
    projectChat && !projectChat.quick ? "full" : mode
  const sharedT = useTranslations("Folder.chat.shared")
  const backendErrorT = useTranslations(
    "Folder.chat.acpConnections.backendErrors"
  )
  // Subscribe to only this conversation's session + derived timeline. Another
  // conversation's streaming token no longer re-renders this view; the timeline
  // selector returns a reference-stable array (memoized per session object) so
  // unrelated dispatches are inert here.
  const session = useConversationRuntimeStore(
    (s) => s.byConversationId.get(conversationId) ?? null
  )
  const [animationScope, setAnimationScope] = useState<number | null>(null)
  useEffect(() => {
    const frame = requestAnimationFrame(() => setAnimationScope(conversationId))
    return () => cancelAnimationFrame(frame)
  }, [conversationId])
  const animationEnabled = animationScope === conversationId && isActive
  const liveMessage = session?.liveMessage ?? null
  const historyStart = session?.detail?.history_start
  const { loadEarlierHistory, refetchDetail } = useConversationRuntimeActions()
  const runtimeTimelineTurns = useConversationRuntimeStore((s) =>
    selectTimelineTurns(s, conversationId)
  )
  const inputDelivery = useAgentInputDelivery()
  const timelineTurns = useMemo(
    () =>
      appendPendingInputTurns(
        runtimeTimelineTurns,
        inputDelivery?.localQueue ?? noQueuedMessages,
        inputDelivery?.pending ?? noAgentInputs,
        sharedT("attachedResources")
      ),
    [
      runtimeTimelineTurns,
      inputDelivery?.localQueue,
      inputDelivery?.pending,
      sharedT,
    ]
  )

  const { setSessionStats } = useSessionStats()

  useEffect(() => {
    if (isActive) {
      setSessionStats(sessionStats)
    }
  }, [isActive, sessionStats, setSessionStats])

  const shouldUseSmoothResize = !(
    isActive &&
    !detailLoading &&
    timelineTurns.length
  )

  const adapterText = useMemo(
    () => ({
      attachedResources: sharedT("attachedResources"),
      toolCallFailed: sharedT("toolCallFailed"),
      runtimeErrors: {
        insufficientBalance: backendErrorT("insufficientBalance"),
        pointsBalanceUnavailable: backendErrorT("pointsBalanceUnavailable"),
        authenticationFailed: backendErrorT("authenticationFailed"),
        permissionDenied: backendErrorT("permissionDenied"),
        rateLimited: backendErrorT("rateLimited"),
        quotaExceeded: backendErrorT("quotaExceeded"),
        modelUnavailable: backendErrorT("modelUnavailable"),
        requestTimeout: backendErrorT("requestTimeout"),
        networkError: backendErrorT("networkError"),
        serviceUnavailable: backendErrorT("serviceUnavailable"),
        requestFailed: backendErrorT("requestFailed"),
        workspaceSwitching: backendErrorT("workspaceSwitching"),
        contextTooLong: backendErrorT("contextTooLong"),
        requestTooLarge: backendErrorT("requestTooLarge"),
        contentRejected: backendErrorT("contentRejected"),
        modelOverloaded: backendErrorT("modelOverloaded"),
        sessionBindingUnavailable: backendErrorT("sessionBindingUnavailable"),
        sessionUnavailable: backendErrorT("sessionUnavailable"),
        toolProtocolError: backendErrorT("toolProtocolError"),
        outputLimitReached: backendErrorT("outputLimitReached"),
        modelStreamInterrupted: backendErrorT("modelStreamInterrupted"),
        imageDownloadFailed: backendErrorT("imageDownloadFailed"),
        imageResourceUnavailable: backendErrorT("imageResourceUnavailable"),
        upstreamStreamTimeout: backendErrorT("upstreamStreamTimeout"),
        invalidRequest: backendErrorT("invalidRequest"),
      },
    }),
    [backendErrorT, sharedT]
  )

  const sessionSyncState = session?.syncState ?? "idle"
  const turnCompletions = session?.turnCompletions
  const persistedSessionId =
    session?.externalId ?? session?.detail?.summary.external_id

  // Per-instance turn adapter: caches per-turn `AdaptedMessage` so unchanged
  // historical turns survive every streaming-token re-render with stable refs.
  const [turnAdapter] = useState<MessageTurnAdapter>(() =>
    createMessageTurnAdapter()
  )

  // Sibling cache mapping each cached `AdaptedMessage` to its derived
  // `ResolvedMessageGroup`, so `HistoricalMessageGroup`'s `memo` can short-
  // circuit on prop reference equality.
  const [groupCache] = useState<WeakMap<AdaptedMessage, ResolvedMessageGroup>>(
    () => new WeakMap()
  )
  const [assistantGroupCache] = useState(() =>
    createMessageGroupCache<ResolvedMessageGroup>()
  )

  const botItems = useBotThreadItems(artifactConversationId)
  const { threadItems } = useMemo(() => {
    const allTurns = timelineTurns.map((item) => item.turn)
    const streamingIndices = new Set<number>()
    const inProgressToolCallIdsByIndex = new Map<number, Set<string>>()
    timelineTurns.forEach((item, i) => {
      if (item.phase === "streaming") {
        streamingIndices.add(i)
        if (item.inProgressToolCallIds && item.inProgressToolCallIds.size > 0) {
          inProgressToolCallIdsByIndex.set(i, item.inProgressToolCallIds)
        }
      }
    })
    const allAdapted = turnAdapter.adapt(
      allTurns,
      adapterText,
      streamingIndices.size > 0 ? streamingIndices : undefined,
      inProgressToolCallIdsByIndex.size > 0
        ? inProgressToolCallIdsByIndex
        : undefined
    )

    // Map each adapted message directly to a render item (1:1).
    // Backend group_into_turns() already ensures each turn is a complete unit.
    const rawItems: NativeThreadItem[] = allAdapted.map((msg, i) => {
      const phase = timelineTurns[i].phase
      const role = msg.role === "tool" ? "assistant" : msg.role
      let group = groupCache.get(msg)
      const forkMessageId = allTurns[i].fork_message_id
      const forkSessionId = forkMessageId ? persistedSessionId : undefined
      const completion = recordedTurnCompletion(turnCompletions, allTurns[i])
      if (
        !group ||
        group.completion !== completion ||
        group.forkTarget?.messageId !==
          (forkSessionId ? forkMessageId : undefined) ||
        group.forkTarget?.sessionId !== forkSessionId
      ) {
        const metrics = getMessageOutputMetrics(timelineTurns[i].turn)
        group = {
          completion,
          id: msg.id,
          sourceMessageIDs: [msg.id],
          forkTarget:
            forkMessageId && forkSessionId
              ? {
                  sessionId: forkSessionId,
                  messageId: forkMessageId,
                }
              : undefined,
          role,
          timestamp: msg.timestamp,
          parts: msg.content,
          resources: msg.userResources ?? [],
          images: msg.userImages ?? [],
          outputCharacters: getResponseCharacterCount(msg.content),
          toolCallIds: metrics.toolCallIds,
          usage: msg.usage,
          duration_ms: msg.duration_ms,
          model: msg.model,
          completed_at: msg.completed_at,
        }
        groupCache.set(msg, group)
      }
      // 时间线已按角色和 ID 去重；阶段和位置变化不能重建整轮组件。
      const key = `${msg.role}-${msg.id}`
      return {
        key,
        kind: "turn" as const,
        group,
        phase,
        showStats: false,
        isRoleTransition: false,
        previousUserIndex: null,
      }
    })

    // Collapse consecutive assistant turn render items into a single rendered
    // turn, so tool-groups straddling a turn boundary fold into one collapsible.
    const items = mergeConsecutiveAssistantTurns(
      mergeBotThread(rawItems, botItems),
      assistantGroupCache
    )

    // Compute showStats, isRoleTransition, and previousUserIndex for each turn.
    // previousUserIndex points at the closest preceding user turn (used by the
    // post-stream stats row's "jump to previous user message" button).
    let lastUserIdx: number | null = null
    for (let idx = 0; idx < items.length; idx++) {
      const item = items[idx]
      if (item.kind !== "turn") continue

      // isRoleTransition: role differs from previous turn item
      if (idx > 0) {
        const prev = items[idx - 1]
        if (prev.kind === "turn" && prev.group.role !== item.group.role) {
          item.isRoleTransition = true
        }
      }

      if (item.group.role === "user") {
        lastUserIdx = idx
      }

      // showStats: only on the last assistant turn before a non-assistant or end
      if (item.group.role === "assistant") {
        const next = items[idx + 1]
        if (!next || next.kind !== "turn" || next.group.role !== "assistant") {
          item.showStats = true
          item.previousUserIndex = lastUserIdx
          const user = lastUserIdx === null ? null : items[lastUserIdx]
          if (user?.kind === "turn") {
            item.promptModel = user.group.model
            item.promptText = extractTextFromParts(user.group.parts)
            item.durationMs = resolveTurnDuration({
              duration_ms: item.group.duration_ms,
              startedAt: user.group.timestamp,
              completedAt: item.group.completed_at,
            })
          }
        }
      }
    }

    const lastTimelineTurn = timelineTurns[timelineTurns.length - 1]
    const lastPhase = lastTimelineTurn?.phase ?? null
    if (
      lastPhase === "optimistic" &&
      !lastTimelineTurn?.pendingInput &&
      (connStatus === "prompting" || sessionSyncState === "awaiting_persist")
    ) {
      const sourceId =
        timelineTurns[timelineTurns.length - 1]?.turn.id ?? "turn"
      items.push({
        key: `pending-typing-${sourceId}`,
        kind: "typing",
        sourceId,
      })
    }

    return { threadItems: items }
  }, [
    botItems,
    adapterText,
    connStatus,
    sessionSyncState,
    timelineTurns,
    turnAdapter,
    groupCache,
    assistantGroupCache,
    persistedSessionId,
    turnCompletions,
  ])

  const lastAssistantItem = useMemo(() => {
    for (let i = threadItems.length - 1; i >= 0; i -= 1) {
      const item = threadItems[i]
      if (item.kind === "turn" && item.group.role === "assistant") return item
    }
    return null
  }, [threadItems])

  // 旧记录把失败和取消都存成 cancelled。仅在最后一轮已有回复时补充中性结果。
  const unfinishedReply =
    session?.detail?.summary.status === "cancelled" &&
    timelineTurns[timelineTurns.length - 1]?.turn.role === "assistant"

  const editT = useTranslations("ConversationFeatures")
  const editablePrompts = useMemo(() => {
    const prompts = new Map<string, EditablePrompt>()
    if (!editMessage || !persistedSessionId) return prompts
    const saved = session?.detail?.turns ?? []
    const local = session?.localTurns ?? []
    const add = (
      turn: (typeof saved)[number],
      options: {
        first: boolean
        live?: boolean
        reply?: (typeof saved)[number]
      }
    ) => {
      const { first, live, reply } = options
      if (turn.role !== "user" || (first && agentType === "claude_code")) return
      if (turn.blocks.some((b) => b.type !== "text" && b.type !== "image"))
        return
      const target = {
        sessionId: persistedSessionId,
        messageId: turn.fork_message_id ?? turn.id,
      }
      const dbId = session?.dbConversationId ?? conversationId
      prompts.set(turn.id, {
        target,
        turnId: turn.id,
        originalText: promptText(turn),
        hasAttachments: turn.blocks.some((b) => b.type === "image"),
        resolve:
          live || (!turn.fork_message_id && agentType === "claude_code")
            ? () =>
                resolveEditHistory({
                  conversationId: dbId,
                  sessionId: persistedSessionId,
                  turn,
                  reply,
                  unavailable: editT("editHistoryPending"),
                })
            : undefined,
      })
    }
    for (const [index, turn] of saved.entries())
      add(turn, { first: (historyStart ?? 0) + index === 0 })
    for (const [index, turn] of local.entries()) {
      if (prompts.has(turn.id)) continue
      const next = local[index + 1]
      add(turn, {
        first: !historyStart && !saved.length && index === 0,
        live: true,
        reply: next,
      })
    }
    return prompts
  }, [
    session?.detail?.turns,
    session?.localTurns,
    session?.dbConversationId,
    conversationId,
    historyStart,
    persistedSessionId,
    editMessage,
    agentType,
    editT,
  ])

  const checkEnabled = !!verificationEntries
  const checkAnchors = useMemo(
    () =>
      checkEnabled
        ? threadItems.map((item): ReplyAnchor | undefined => {
            if (
              item.kind !== "turn" ||
              item.phase !== "persisted" ||
              item.group.role !== "assistant"
            )
              return
            const group = item.group
            let fingerprint = replyTextKeys.get(group)
            if (!fingerprint) {
              fingerprint = replyFingerprint(extractTextFromParts(group.parts))
              replyTextKeys.set(group, fingerprint)
            }
            const user =
              item.previousUserIndex === null
                ? undefined
                : threadItems[item.previousUserIndex]
            const start = Date.parse(
              user?.kind === "turn" ? user.group.timestamp : group.timestamp
            )
            const end = Date.parse(group.completed_at ?? group.timestamp)
            if (!Number.isFinite(start) || !Number.isFinite(end)) return
            return {
              messageId: group.id,
              nativeId: group.forkTarget?.messageId,
              promptId: user?.kind === "turn" ? user.group.id : undefined,
              start,
              end: Math.max(start, end),
              fingerprint,
            }
          })
        : [],
    [checkEnabled, threadItems]
  )
  const checks = useMemo(
    () => placeVerifications(checkAnchors, verificationEntries ?? noChecks),
    [checkAnchors, verificationEntries]
  )

  const botQuestionIndices = useMemo(() => {
    const indices = new Map<number, number>()
    threadItems.forEach((item, index) => {
      if (
        item.kind === "bot-message" &&
        item.message.senderKind === "user" &&
        item.message.runId !== null
      )
        indices.set(item.message.runId, index)
    })
    return indices
  }, [threadItems])
  const renderThreadItem = useCallback(
    (item: ThreadRenderItem, index: number) => {
      switch (item.kind) {
        case "bot-message":
          return (
            <ConversationBotTurn
              item={item}
              rootIndex={
                item.message.runId === null
                  ? undefined
                  : botQuestionIndices.get(item.message.runId)
              }
            />
          )
        case "turn": {
          const pt = item.isRoleTransition ? 16 : 0
          return (
            <MessageEntrance
              conversationId={conversationId}
              messageId={item.group.id}
              role={item.group.role}
              phase={item.phase}
              enabled={animationEnabled}
            >
              <div
                data-message-nav-index={index}
                style={pt > 0 ? { paddingTop: pt } : undefined}
              >
                <HistoricalMessageGroup
                  group={item.group}
                  checkAnchor={checkAnchors[index]}
                  completion={
                    item.group.completion ??
                    (item.key === lastAssistantItem?.key && unfinishedReply
                      ? "interrupted"
                      : null)
                  }
                  durationMs={item.durationMs}
                  liveMessage={
                    liveMessage &&
                    item.phase === "streaming" &&
                    item.key === lastAssistantItem?.key
                      ? liveMessage
                      : null
                  }
                  conversationId={conversationId}
                  artifactConversationId={resolvedArtifactConversationId}
                  agentType={agentType}
                  modelOptions={modelOptions}
                  gatewayModels={gatewayModels}
                  promptModel={
                    agentType === "claude_code" ? item.promptModel : null
                  }
                  enableUserMemoryActions={enableUserMemoryActions}
                  dimmed={item.phase === "optimistic"}
                  showStats={
                    !projectChat &&
                    item.showStats &&
                    (item.phase !== "streaming" ||
                      item.key === lastAssistantItem?.key)
                  }
                  previousUserIndex={item.previousUserIndex}
                  promptText={item.promptText}
                  isResponseComplete={item.phase === "persisted"}
                  isStreaming={
                    isActive &&
                    item.phase === "streaming" &&
                    connStatus === "prompting"
                  }
                  showCurrentReplyArtifacts={item.phase !== "optimistic"}
                  animationEnabled={animationEnabled}
                  conversationDisplayMode={conversationDisplayMode}
                  collapseCompletedTurn={collapseCompletedTurn}
                  autoOpenErrors={autoOpenErrors}
                  isLatest={item.key === lastAssistantItem?.key}
                  editAction={
                    editMessage &&
                    item.phase === "persisted" &&
                    item.group.role === "user" ? (
                      <EditSentMessage
                        prompt={editablePrompts.get(item.group.id)}
                        disabled={editDisabled}
                        submit={editMessage}
                      />
                    ) : undefined
                  }
                  actions={
                    item.phase === "persisted" &&
                    (item.group.forkTarget ||
                      item.key === lastAssistantItem?.key)
                      ? sessionActions?.(item.group.forkTarget ?? null)
                      : undefined
                  }
                />
                {checks.has(index) && (
                  <ReplyVerifications entries={checks.get(index)!} />
                )}
              </div>
            </MessageEntrance>
          )
        }
        case "typing":
          if (projectChat?.quick) return null
          return (
            <MessageEntrance
              conversationId={conversationId}
              messageId={`typing-${item.sourceId}`}
              role="assistant"
              phase="streaming"
              enabled={animationEnabled}
            >
              <PendingTypingIndicator
                agentType={agentType}
                contextKey={activityContextKey}
                startedAt={liveMessage?.startedAt ?? null}
                message={liveMessage}
              />
            </MessageEntrance>
          )
        default:
          return null
      }
    },
    [
      agentType,
      activityContextKey,
      connStatus,
      isActive,
      liveMessage,
      animationEnabled,
      conversationId,
      resolvedArtifactConversationId,
      enableUserMemoryActions,
      projectChat,
      conversationDisplayMode,
      collapseCompletedTurn,
      autoOpenErrors,
      lastAssistantItem?.key,
      modelOptions,
      gatewayModels,
      unfinishedReply,
      sessionActions,
      editablePrompts,
      botQuestionIndices,
      checks,
      checkAnchors,
      editMessage,
      editDisabled,
    ]
  )

  const emptyState = useMemo(
    () =>
      hideEmptyState ? null : (
        <DirectChatIntro>
          <div className="px-4 py-12 text-center">
            <p className="text-muted-foreground text-sm">
              {t("emptyConversation")}
            </p>
          </div>
        </DirectChatIntro>
      ),
    [hideEmptyState, t]
  )

  // Sub-agents delegated in the LAST agent reply. Scan the merged timeline
  // backward for the most recent assistant turn (the live streaming turn is
  // merged in too, so this covers both live and historical), and pull its
  // `delegate_to_agent` tool calls. The status-row popover shows only while the
  // last reply carries delegation cards — a newer non-delegating reply clears it.
  const lastAssistantGroup = lastAssistantItem?.group ?? null
  const lastAssistantDelegations = useMemo(
    () =>
      lastAssistantGroup
        ? extractDelegationSources(lastAssistantGroup.parts)
        : EMPTY_DELEGATIONS,
    [lastAssistantGroup]
  )
  // 导航和返回当前回复按钮共用虚拟列表发布的滚动句柄。
  const scrollApiRef = useRef<MessageScrollContextValue | null>(null)
  const returnToActivity = useCallback(() => {
    const index = threadItems.findIndex(
      (item) => item.key === lastAssistantItem?.key
    )
    if (index >= 0) scrollApiRef.current?.scrollToIndex(index, { align: "end" })
  }, [threadItems, lastAssistantItem?.key])
  // 短横线始终可见；提问与回复摘要共用现有的消息分组和虚拟列表索引。
  const navEntries = useMemo<MessageNavEntry[]>(() => {
    if (!showMessageNav) return EMPTY_NAV_ENTRIES
    const entries: MessageNavEntry[] = []
    for (let i = 0; i < threadItems.length; i++) {
      const item = threadItems[i]
      if (item.kind !== "turn") continue
      if (item.group.role === "user") {
        entries.push({
          threadIndex: i,
          turnId: item.group.id,
          ordinal: entries.length + 1,
          label: extractTextFromParts(item.group.parts).slice(
            0,
            MESSAGE_NAV_PREVIEW_LENGTH
          ),
          preview: "",
        })
      } else if (item.group.role === "assistant" && entries.length > 0) {
        const entry = entries[entries.length - 1]
        if (entry.preview.length >= MESSAGE_NAV_PREVIEW_LENGTH) continue
        entry.preview = [entry.preview, extractTextFromParts(item.group.parts)]
          .filter(Boolean)
          .join("\n")
          .slice(0, MESSAGE_NAV_PREVIEW_LENGTH)
      }
    }
    return entries.length > 0 ? entries : EMPTY_NAV_ENTRIES
  }, [showMessageNav, threadItems])

  const hasRenderableContent = threadItems.length > 0 || Boolean(liveMessage)

  if (detailLoading && !hasRenderableContent) {
    return (
      <div className="flex h-full items-center justify-center">
        <div className="flex items-center gap-2 text-sm text-muted-foreground">
          <Loader2 className="h-4 w-4 animate-spin" />
          <span>{t("loading")}</span>
        </div>
      </div>
    )
  }

  // ACP load failures always replace content: even when the local DB has
  // the conversation, the agent can't resume it, so silently rendering
  // the history would mislead the user into thinking a follow-up message
  // would extend the same native agent session.
  const blockingLoadError = acpLoadError ?? null
  const fallbackLoadError =
    detailError && !hasRenderableContent ? detailError : null
  const renderedLoadError = blockingLoadError ?? fallbackLoadError
  if (renderedLoadError) {
    const showActions = Boolean(
      onReload || onNewSession || onContinueWithContext
    )
    const reloading = detailLoading
    return (
      <div role="alert" className="flex h-full items-center justify-center p-6">
        <div className="flex max-w-md flex-col items-center gap-4 text-center">
          <AlertCircle
            aria-hidden="true"
            className="h-8 w-8 text-destructive"
          />
          <div className="space-y-1">
            <h3 className="text-sm font-medium">{t("errorTitle")}</h3>
            <p className="text-sm text-muted-foreground break-words">
              {renderedLoadError}
            </p>
          </div>
          {showActions && (
            <div className="flex flex-wrap items-center justify-center gap-2">
              {onReload && (
                <Button
                  size="sm"
                  onClick={onReload}
                  disabled={reloading || continueWithContextLoading}
                  aria-busy={reloading}
                >
                  {reloading ? (
                    <Loader2
                      aria-hidden="true"
                      className="me-1.5 h-4 w-4 animate-spin"
                    />
                  ) : (
                    <RefreshCw aria-hidden="true" className="me-1.5 h-4 w-4" />
                  )}
                  {t("errorActionReload")}
                </Button>
              )}
              {onNewSession && (
                <Button
                  size="sm"
                  variant="outline"
                  onClick={onNewSession}
                  disabled={continueWithContextLoading}
                >
                  <Plus aria-hidden="true" className="me-1.5 h-4 w-4" />
                  {t("errorActionNewSession")}
                </Button>
              )}
              {onContinueWithContext && (
                <Button
                  size="sm"
                  variant="outline"
                  onClick={onContinueWithContext}
                  disabled={continueWithContextLoading || reloading}
                  aria-busy={continueWithContextLoading}
                >
                  {continueWithContextLoading ? (
                    <Loader2
                      aria-hidden="true"
                      className="me-1.5 h-4 w-4 animate-spin"
                    />
                  ) : (
                    <TextQuote aria-hidden="true" className="me-1.5 h-4 w-4" />
                  )}
                  {t(
                    continueWithContextLoading
                      ? "errorActionContinueContextLoading"
                      : "errorActionContinueContext"
                  )}
                </Button>
              )}
            </div>
          )}
        </div>
      </div>
    )
  }

  return (
    <UiActionsProvider
      ask={onUiAsk}
      conversationId={conversationId}
      persistedConversationId={resolvedArtifactConversationId}
    >
      <BackgroundTaskStatusScope turns={timelineTurns}>
        <ConversationHistoryControls
          key={conversationId}
          historyStart={historyStart}
          canReload={
            (resolvedArtifactConversationId ?? 0) > 0 && hasRenderableContent
          }
          loading={session?.detailLoading ?? false}
          error={detailError}
          onReload={() =>
            refetchDetail(conversationId, {
              preserveLive: !session?.detail || connStatus === "prompting",
            })
          }
          onLoadEarlier={() => loadEarlierHistory(conversationId)}
          scrollApiRef={scrollApiRef}
        />
        <MessageThread
          className="flex-1 min-h-0 @container/message-thread"
          resize={shouldUseSmoothResize ? "smooth" : undefined}
        >
          <AutoScrollOnSend signal={sendSignal} />
          <VirtualizedMessageThread
            items={threadItems}
            historyStart={historyStart}
            getItemKey={getThreadItemKey}
            renderItem={renderThreadItem}
            emptyState={emptyState}
            scrollApiRef={scrollApiRef}
            scrollPositionRef={scrollPositionRef}
            className={
              showMessageNav ? "@max-[930px]/message-thread:ps-12" : undefined
            }
          />
          {showMessageNav && (
            <ConversationMessageNav
              key={conversationId}
              entries={navEntries}
              scrollApiRef={scrollApiRef}
            />
          )}
          {!projectChat?.quick && (
            <ConversationProgressButton
              key={conversationId}
              version={liveMessage}
              latestId={lastAssistantGroup?.id}
              prompting={connStatus === "prompting"}
              onReturnToReply={returnToActivity}
            />
          )}
        </MessageThread>
        {!projectChat && connStatus === "prompting" && (
          <LiveTurnStats
            onReturnToActivity={returnToActivity}
            agentType={agentType}
            contextKey={activityContextKey}
            message={liveMessage}
            parts={lastAssistantGroup?.parts}
            modelName={modelName}
            subAgentControl={
              lastAssistantDelegations.length > 0 ? (
                <SubAgentDelegationsPopover
                  delegations={lastAssistantDelegations}
                />
              ) : null
            }
            trailingStatus={liveTrailingStatus}
            onCancel={onCancel}
            isAwaitingUserInput={isAwaitingUserInput}
          />
        )}
        {connStatus !== "prompting" && standaloneStatus}
        {/* 文件和产物入口保持在左上角；消息导航在滚动区中部独立显示。 */}
        <div className="pointer-events-none absolute start-0 top-4 z-20 flex max-w-[min(22rem,calc(100%-2rem))] flex-col items-start gap-2">
          {showMessageNav && <WorkspaceFilesDialog />}
          {showMessageNav && (
            <TaskArtifactsDialog
              conversationId={resolvedArtifactConversationId}
            />
          )}
        </div>
      </BackgroundTaskStatusScope>
    </UiActionsProvider>
  )
}
