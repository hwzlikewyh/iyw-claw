"use client"

import type { ReplyAnchor } from "@/lib/side-question"
import { useConversationVerifications } from "@/hooks/use-conversation-verifications"
import { useNativePromptSuggestion } from "@/hooks/use-native-prompt-suggestion"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { PersistentTaskStrip } from "@/components/chat/persistent-task-strip"
import { buildVirtualConversationId } from "@/lib/conversation-window-state"
import type { RuntimeTask } from "@/lib/runtime-tasks"
import { RuntimeTaskPanel } from "@/components/chat/runtime-task-panel"

import { scheduleAcpPreparation } from "@/lib/acp-session-preparation"
import { ensureDraftPluginWorkspace } from "@/lib/plugin-draft-context"

import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent as ReactPointerEvent,
} from "react"
import {
  Copy,
  Download,
  FileCode,
  FileImage,
  FileText,
  Info,
  RefreshCw,
  SquarePen,
  X,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import {
  isCurrentPromptReceipt,
  useAcpActions,
  useAcpEvent,
  useConnectionStore,
} from "@/contexts/acp-connections-context"
import { useActiveFolder } from "@/contexts/active-folder-context"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import {
  useTabActions,
  useTabStore,
  type TabItem,
} from "@/contexts/tab-context"
import { groupOfTab, isReparentUnmount } from "@/stores/tab-store"
import { useSessionStats } from "@/contexts/session-stats-context"
import { useTaskContext } from "@/contexts/task-context"
import { useIywAccount } from "@/contexts/iyw-account-context"
import { useAccountChatRequestsBlocked } from "@/components/account/use-account-request-guard"
import { isLocalDesktop } from "@/lib/platform"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import {
  ProjectChat,
  useProjectChat,
  useProjectInput,
} from "@/components/workbench/apps/project-chat"
import { useProjectActions } from "@/components/layout/use-new-project"
import { cn, copyTextFromMenu, randomUUID } from "@/lib/utils"
import { useConnectionLifecycle } from "@/hooks/use-connection-lifecycle"
import { useContextWindowSync } from "@/hooks/use-context-window-sync"
import {
  COMPACTION_THRESHOLD_CONFIG_ID,
  CONTEXT_WINDOW_CONFIG_ID,
  isContextBudgetConfigId,
} from "@/lib/model-context-window"
import { useDocumentVisibility } from "@/hooks/use-document-visibility"
import { useInactiveConversationHistory } from "@/hooks/use-inactive-conversation-history"
import { useIsMobile } from "@/hooks/use-mobile"
import { useMessageQueue, type QueuedMessage } from "@/hooks/use-message-queue"
import { useQueueSetup, type QueueActivity } from "@/hooks/use-queue-setup"
import { useQueuedInputSubmission } from "@/hooks/use-queued-input-submission"
import {
  isQueuedInputDraft,
  newQueuedInputId,
  queuedInputDraftKey,
} from "@/lib/queued-input-drafts"
import {
  useMessageQueuePreference,
  type MessageQueueBehavior,
} from "@/hooks/use-message-queue-preference"
import { useSortedAvailableAgents } from "@/hooks/use-sorted-available-agents"
import { MessageListView } from "@/components/message/message-list-view"
import type { MessageScrollPosition } from "@/components/message/virtualized-message-thread"
import { ConversationShell } from "@/components/chat/conversation-shell"
import { SessionForkButton } from "@/components/chat/session-fork-button"
import { SessionConfigStaleBanner } from "@/components/chat/session-config-stale-banner"
import { ConversationRequestStatus } from "@/components/chat/conversation-request-status"
import { BackgroundTasksChip } from "@/components/chat/background-tasks-chip"
import { FeedbackNotesDisplay } from "@/components/chat/feedback-notes-display"
import { FeedbackDialog } from "@/components/chat/feedback-dialog"
import { useFeedbackEnabled } from "@/hooks/use-feedback-enabled"
import { useSessionFeedback } from "@/hooks/use-session-feedback"
import { EditSendError, useSessionFork } from "@/hooks/use-session-fork"
import { AgentSelector } from "@/components/chat/agent-selector"
import { ConversationChatInput } from "@/components/bot-groups/conversation-chat-input"
import { useBoundBotId } from "@/components/bot-groups/direct-conversation"
import {
  captureConversationWindowDraft,
  seedConversationWindowDraft,
} from "@/lib/conversation-window-draft"
import { stripEmbeddedReferences } from "@/lib/composer-draft-sanitize"
import { WelcomeHero } from "@/components/chat/welcome-hero"
import {
  pluginDraftVisible,
  usePluginComposerContext,
} from "@/lib/plugin-composer-context"
import { prepareDeferredPluginForSend } from "@/lib/plugin-send-preparation"
import { WelcomeLayout } from "@/components/chat/welcome-layout"
import { QuickActions } from "@/components/chat/quick-actions"
import welcomeComposerStyles from "@/components/chat/welcome-composer.module.css"
import type { ComposerInjectContent } from "@/components/chat/message-input"
import { useSideQuestion } from "@/hooks/use-side-question"
import { SideQuestionPanel } from "@/components/chat/side-question-panel"
import { parseSideQuestion } from "@/lib/side-question"
import { ScrollArea } from "@/components/ui/scroll-area"
import {
  type ForkResult,
  type ForkTarget,
  acpGetAgentStatus,
  createChatConversation,
  createConversation,
  updateConversationStatus,
  deleteAgentInput,
  forceAgentInputsThrough,
  getConversationContextPrimer,
  openSettingsWindow,
  queueAgentInput,
  reviseAgentInput,
  reorderAgentInputs,
  retryAgentInput,
  skillActivationSet,
  skillInventoryList,
  submitAgentInput,
  updateConversationModel,
} from "@/lib/api"
import { skillMarketInstall } from "@/lib/skill-market"
import { toErrorMessage } from "@/lib/app-error"
import {
  flushRetryDelayMs,
  forkSendBlockedByQueue,
  canConnectionSendPrompt,
  canConnectionAcceptPrompt,
  shouldBlockUnboundSend,
  shouldQueueBeforeConnection,
  shouldQueueDirectSend,
  shouldRejectDuplicateCreate,
} from "@/lib/queue-flush"
import { isTransientConnectionSendError } from "@/lib/turn-busy"
import { reportSendEvent } from "@/lib/send-diagnostics"
import {
  getConversationIdByExternalIdFromStore,
  getRuntimeSession,
  useConversationRuntimeActions,
  useConversationRuntimeStore,
} from "@/stores/conversation-runtime-store"
import { useShallow } from "zustand/react/shallow"
import { useConversationDetail } from "@/hooks/use-conversation-detail"
import {
  buildOptimisticUserTurnFromDraft,
  getPromptDraftDisplayText,
} from "@/lib/prompt-draft"
import {
  type AgentInputItem,
  type AgentOptionsSnapshot,
  type AgentType,
  type InputDelivery,
  type ContentBlock,
  type EventEnvelope,
  type MessageTurn,
  type PromptDraft,
  type QuestionAnswer,
  type SessionConfigOptionInfo,
  type UserMessageBlock,
  type PromptSkillPackage,
  type SkillInventorySnapshot,
} from "@/lib/types"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import {
  getFixedAgentOptions,
  hasAuthoritativeFixedAgentOptions,
  loadFixedAgentOptions,
  refreshFixedAgentOptions,
} from "@/lib/fixed-agent-options"
import {
  reconcileModelConfigValues,
  resolveModelReasoningEffort,
} from "@/lib/gateway-model-catalog"
import {
  defaultModelFor,
  modelAvailabilityStatus,
  modelEnabled,
  useModelAvailability,
} from "@/lib/model-availability"
import {
  hasManagedGatewayModelProjection,
  modelReapplyTimeoutMs,
} from "@/lib/agent-model-switch"
import {
  currentModelName,
  isReasoningConfigOption,
  isModelConfigOption,
} from "@/lib/model-config-groups"
import { planSessionConfigSync } from "@/lib/session-config-compat"
import { compareSessionControlInventory } from "@/lib/session-control-compat"
import { isInsufficientBalanceError } from "@/lib/agent-runtime-error"
import type { SessionConfigTranslator } from "@/lib/session-config-localization"
import { usePluginWindowContext } from "@/hooks/use-plugin-window-context"

function reconcileConversationConfigValues(
  snapshot: AgentOptionsSnapshot,
  current: Record<string, string>
): Record<string, string> {
  const reconciled = reconcileModelConfigValues(snapshot, current)
  if (reconciled.model === current.model) return reconciled

  const next = { ...reconciled }
  if (current.model) next.model = current.model
  else delete next.model
  const currentKeys = Object.keys(current)
  const unchanged =
    currentKeys.length === Object.keys(next).length &&
    currentKeys.every((key) => current[key] === next[key])
  return unchanged ? current : next
}

function resolveModelReasoningConfig(
  agentType: AgentType,
  options: SessionConfigOptionInfo[],
  modelId: string
): { configId: string; value: string | null } | null {
  const reasoningOption = options.find(isReasoningConfigOption)
  const modelOption = options.find(isModelConfigOption)
  if (!reasoningOption || modelOption?.kind.type !== "select") return null
  const targetModel = modelOption.kind.options.find(
    (option) => option.value === modelId
  )
  const savedValues = getSavedModelConfigPreferences(agentType)[modelId]
  const savedValue =
    savedValues?.[reasoningOption.id] ?? savedValues?.reasoning_effort
  return {
    configId: reasoningOption.id,
    value: targetModel
      ? resolveModelReasoningEffort(targetModel, savedValue)
      : null,
  }
}

function scenarioPackageReady(
  snapshot: SkillInventorySnapshot,
  packageRef: PromptSkillPackage,
  agentType: AgentType
): boolean {
  const root = snapshot.skills.find((skill) =>
    skill.observations.some(
      (observation) =>
        observation.marketSkillId === packageRef.id &&
        observation.installedVersion === packageRef.version
    )
  )
  if (!root) return false
  const byId = new Map(snapshot.skills.map((skill) => [skill.skillId, skill]))
  const pending = [root.skillId]
  const visited = new Set<string>()
  while (pending.length > 0) {
    const skillId = pending.pop()
    if (!skillId || visited.has(skillId)) continue
    visited.add(skillId)
    const skill = byId.get(skillId)
    if (
      !skill ||
      !skill.agentStates.some(
        (state) => state.agentType === agentType && state.actualEnabled
      )
    ) {
      return false
    }
    pending.push(...skill.dependencies)
  }
  return true
}

function scenarioPackageRoot(
  snapshot: SkillInventorySnapshot,
  packageRef: PromptSkillPackage
) {
  return snapshot.skills.find((skill) =>
    skill.observations.some(
      (observation) =>
        observation.marketSkillId === packageRef.id &&
        observation.installedVersion === packageRef.version
    )
  )
}

function scenarioPackageTargetsAgent(
  snapshot: SkillInventorySnapshot,
  packageRef: PromptSkillPackage,
  agentType: AgentType
): boolean {
  const root = scenarioPackageRoot(snapshot, packageRef)
  return Boolean(
    root?.observations.some((observation) =>
      observation.locations.some((location) =>
        location.agentTypes.includes(agentType)
      )
    )
  )
}

class ScenarioAgentNotReadyError extends Error {
  readonly agentType: AgentType

  constructor(agentType: AgentType) {
    super("scenario_agent_not_ready")
    this.name = "ScenarioAgentNotReadyError"
    this.agentType = agentType
  }
}

function scenarioPackageErrorMessage(
  error: unknown,
  agentType: AgentType,
  notReadyMessage: (agentType: AgentType) => string
): string {
  const raw = toErrorMessage(error)
  const notReady =
    error instanceof ScenarioAgentNotReadyError ||
    /(?:validation error:\s*)?.*is not installed/i.test(raw)
  if (notReady) {
    return notReadyMessage(
      error instanceof ScenarioAgentNotReadyError ? error.agentType : agentType
    )
  }
  return raw
}

async function prepareScenarioPackage(
  packageRef: PromptSkillPackage,
  agentType: AgentType,
  workspacePath?: string
) {
  const agent = await acpGetAgentStatus(agentType)
  if (!agent.enabled || !agent.available || !agent.installed_version?.trim()) {
    throw new ScenarioAgentNotReadyError(agentType)
  }
  let snapshot = await skillInventoryList(workspacePath)
  if (!scenarioPackageTargetsAgent(snapshot, packageRef, agentType)) {
    await skillMarketInstall(packageRef.id, packageRef.version, [agentType])
    snapshot = await skillInventoryList(workspacePath)
  }
  if (!scenarioPackageReady(snapshot, packageRef, agentType)) {
    const root = scenarioPackageRoot(snapshot, packageRef)
    if (!root) throw new Error("技能包安装记录不存在")
    const result = await skillActivationSet({
      skillId: root.skillId,
      scope: root.scope,
      workspacePath,
      agentType,
      enabled: true,
      expectedRevision: snapshot.revision,
    })
    if (result.error) throw new Error(result.error)
    snapshot = await skillInventoryList(workspacePath)
  }
  if (!scenarioPackageReady(snapshot, packageRef, agentType)) {
    throw new Error("技能包或依赖未能对当前 Agent 启用")
  }
}
import {
  getSavedModeId,
  getSavedModelConfigPreferences,
  getSavedPrefsForConnect,
  replaceConfigPreferences,
  saveConfigPreference,
  saveModelConfigPreference,
  saveModePreference,
} from "@/lib/selector-prefs-storage"
import {
  adoptLegacyNewConversationDraft,
  buildConversationDraftStorageKey,
  buildNewConversationDraftStorageKey,
  clearMessageInputDraft,
  moveMessageInputDraft,
  saveMessageInputDraft,
  saveMessageInputDraftV2,
  subscribeMessageInputDraftPresence,
} from "@/lib/message-input-draft"
import { computeRects, leafIds, type GroupRect } from "@/lib/tab-group-layout"
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger,
  ContextMenuTrigger,
} from "@/components/ui/context-menu"
import {
  exportAsHtml,
  exportAsImage,
  exportAsMarkdown,
  ExportTooLongError,
  type ExportLabels,
} from "@/lib/export-conversation"
import { resolveActiveSessionDetails } from "./active-session-details"
import { SessionDetailsDialog } from "./session-details-dialog"
import { GroupSplitHandle } from "./group-split-handle"
import { TabBar } from "@/components/tabs/tab-bar"

interface ConversationTabViewProps {
  tabId: string
  conversationId: number | null
  agentType: AgentType
  workingDir?: string
  isActive: boolean
  isVisible: boolean
  /** Drive the composer's flowing active-session border. True only for the
   *  active tab while tiled across multiple sessions — the one place the flow
   *  serves as the "which tile is active" cue. Distinct from `isActive`, which
   *  also governs auto-focus/connect and is true even for a lone session. */
  showActiveFlow: boolean
  reloadSignal: number
  groupId: string
}

interface PendingPromptRecovery {
  connectionId: string
  draft: PromptDraft
  modeId: string | null
  requeued: boolean
}

/** Build a user `MessageTurn` from a broadcast `user_message` (event or
 *  snapshot `pending_user_message`). Used by cross-client VIEWERS to render the
 *  sender's prompt. The turn `id` is the broadcast `message_id` so the runtime
 *  reducer can dedup it idempotently. */
function buildUserTurnFromMessageBlocks(
  messageId: string,
  blocks: UserMessageBlock[]
): MessageTurn {
  const contentBlocks: ContentBlock[] = blocks.map((b) =>
    b.type === "image"
      ? {
          type: "image",
          data: b.data,
          mime_type: b.mime_type,
          uri: b.uri ?? null,
        }
      : { type: "text", text: b.text }
  )
  return {
    id: messageId,
    role: "user",
    blocks: contentBlocks,
    timestamp: new Date().toISOString(),
  }
}

function closeTabAfterDraftOpened(tabId: string) {
  const state = useTabStore.getState()
  const active = state.rawTabs.find((tab) => tab.id === state.activeTabId)
  if (active?.conversationId === null) state.closeTab(tabId)
}

const ConversationTabView = memo(function ConversationTabView({
  tabId,
  conversationId,
  agentType,
  workingDir,
  isActive,
  isVisible,
  showActiveFlow,
  reloadSignal,
  groupId,
}: ConversationTabViewProps) {
  const isDocumentVisible = useDocumentVisibility()
  const { status: accountStatus, profile: accountProfile } = useIywAccount()
  const requestsBlocked = useAccountChatRequestsBlocked()
  const [catalogVersion, setCatalogVersion] = useState(0)
  const t = useTranslations("Folder.conversation")
  const tWelcome = useTranslations("Folder.chat.welcomeInputPanel")
  const tBots = useTranslations("BotGroups")
  const tAgentInput = useTranslations("Folder.chat.agentInput")
  const tRuntimeTasks = useTranslations("RuntimeTasks")
  const tAutoContinuation = useTranslations(
    "Folder.chat.acpConnections.autoContinuation"
  )
  const sharedT = useTranslations("Folder.chat.shared")
  const tConfig = useTranslations("Folder.chat.messageInput")
  const refreshConversations = useAppWorkspaceStore(
    (s) => s.refreshConversations
  )
  const upsertFolder = useAppWorkspaceStore((s) => s.upsertFolder)
  // Subscribe to ONLY this tab's own row (identified by `tabId`), not the whole
  // `tabs` array — so a sibling tab changing, or a tab-switch (isActive rides in
  // as a prop), never re-renders this keep-alive panel. `find` returns the same
  // object reference across derives until this tab itself changes.
  const ownTab = useTabStore(
    (s) => s.tabs.find((tab) => tab.id === tabId) ?? null
  )
  // Resolve this panel's folder from ITS OWN tab, not the global active folder.
  // A keep-alive panel for a background tab must NOT re-render when the active
  // tab switches to a different folder. For the active tab this equals the old
  // `activeFolderId` (which is itself derived from the active tab's folderId via
  // `syncActiveFolderId`); it also avoids the brief post-switch window where the
  // global `activeFolderId` still lags on the previous tab's folder (same
  // rationale as the per-tab `workingDir` used for the connection below).
  const ownFolderId = ownTab?.folderId ?? null
  const folder = useAppWorkspaceStore((s) =>
    ownFolderId != null
      ? (s.allFolders.find((f) => f.id === ownFolderId) ?? null)
      : null
  )
  const folderId = ownFolderId ?? 0
  const {
    bindConversationTab,
    setChatDraftWorkingDir,
    setTabRuntimeConversationId,
    pinTab,
    openNewConversationTab,
    consumePendingComposerText,
    confirmDraftAgent,
    setDraftAgentFromFallback,
  } = useTabActions()
  const { setSessionStats } = useSessionStats()
  const {
    appendOptimisticTurn,
    removeOptimisticTurn,
    appendViewerUserTurn,
    completeTurn,
    refetchDetail,
    syncTurnMetadata,
    removeConversation,
    setAcpLoadError,
    setDbConversationId,
    setExternalId,
    setLiveMessage,
    setPendingCleanup,
    setSyncState,
  } = useConversationRuntimeActions()
  const acpActions = useAcpActions()
  const connectionStore = useConnectionStore()

  // Stable runtime session key — set once at mount, never changes.
  // For new conversations this is a virtual (negative) ID; for existing
  // conversations opened from the sidebar it equals the real DB ID.
  const [effectiveConversationId] = useState(
    () => conversationId ?? buildVirtualConversationId(`draft-${tabId}`)
  )
  const [createdConversationId, setCreatedConversationId] = useState<
    number | null
  >(null)
  const dbConversationId = conversationId ?? createdConversationId
  // 单聊从草稿起就固定使用同一个输入框。首次建会话时切换欢迎页会使在途身份校验失效。
  const directChat = !!useBoundBotId(tabId, dbConversationId)
  const {
    sortedTypes: usableAgentTypes,
    fresh: agentsLoaded,
    refresh: refreshAgents,
  } = useSortedAvailableAgents()
  const [draftAgentType, setDraftAgentType] = useState<AgentType>(agentType)
  const selectedAgent =
    conversationId != null
      ? agentType
      : agentsLoaded && !usableAgentTypes.includes(draftAgentType)
        ? (usableAgentTypes[0] ?? draftAgentType)
        : draftAgentType
  useEffect(() => {
    if (accountStatus !== "authenticated" || accountProfile?.workspace_pending)
      return
    let active = true
    // SDK 目录就绪后重新读取，首次安装时早发的模型请求可能缺少映射。
    void loadFixedAgentOptions(selectedAgent).then(() => {
      if (active) setCatalogVersion((version) => version + 1)
    })
    return () => {
      active = false
    }
  }, [
    accountStatus,
    accountProfile?.workspace_pending,
    selectedAgent,
    agentsLoaded,
    usableAgentTypes,
  ])
  useEffect(() => {
    if (
      conversationId !== null ||
      accountStatus !== "authenticated" ||
      accountProfile?.workspace_pending
    )
      return
    void refreshFixedAgentOptions(selectedAgent).then(() =>
      setCatalogVersion((version) => version + 1)
    )
  }, [
    conversationId,
    accountStatus,
    accountProfile?.workspace_pending,
    selectedAgent,
  ])
  // Seed from localStorage so the React state reflects the user's saved
  // mode for this agent immediately on mount. Without this seed, a reuse-
  // path connect (idle window after a refresh, before the agent is GC'd)
  // would silently fall back to whatever `current_mode_id` the backend
  // happens to be on: `handleModeChange` updates only React state and
  // localStorage, not the agent — the agent gets synced inside
  // `handleSend` by diffing `modeId` against `modes.current_mode_id`.
  // A null seed here means that diff is "agent default vs null", which
  // resolves the displayed mode through `conn.modes.current_mode_id`
  // and never triggers the catch-up `setMode`.
  const [modeId, setModeId] = useState<string | null>(() =>
    getSavedModeId(agentType)
  )
  const [draftConfigValues, setDraftConfigValues] = useState<
    Record<string, string>
  >(() => getSavedPrefsForConnect(agentType).configValues ?? {})
  const [modelReapplyAttempt, setModelReapplyAttempt] = useState<{
    target: string
    sourceConnectionId: string
    replacementConnectionId: string | null
    startedAt: number
  } | null>(null)
  const [requestedModel, setRequestedModel] = useState<string | null>(null)
  const requestedModelRef = useRef<string | null>(null)
  const manualModelSelectionRef = useRef<string | null>(null)
  const updateRequestedModel = useCallback((model: string | null) => {
    requestedModelRef.current = model
    setRequestedModel(model)
  }, [])
  const clearRequestedModel = useCallback((model: string) => {
    if (requestedModelRef.current !== model) return
    requestedModelRef.current = null
    setRequestedModel(null)
  }, [])
  const [failedModel, setFailedModel] = useState<string | null>(null)
  useEffect(() => {
    manualModelSelectionRef.current = null
    updateRequestedModel(null)
    setModelReapplyAttempt(null)
    setFailedModel(null)
  }, [selectedAgent, updateRequestedModel])
  const [sendSignal, setSendSignal] = useState(0)
  const usableAgentCount = usableAgentTypes.length
  const [hasSentMessage, setHasSentMessage] = useState(false)
  const [quickActionInject, setQuickActionInject] =
    useState<ComposerInjectContent | null>(null)
  const [contextPrimerLoading, setContextPrimerLoading] = useState(false)

  const hasPersistedConversation = dbConversationId != null
  const preparedPluginConversationId = usePluginComposerContext(
    (state) => state.entries[tabId]?.preparedConversationId
  )

  // A folderless chat draft before its first send (chat tab, not yet persisted).
  // Used to trigger the eager scratch-dir prepare below, which gives the draft a
  // real workingDir so the ACP connection can start as early as possible. The
  // composer remains usable meanwhile and queues submissions until ready. Once
  // bound it has a persisted row + workingDir and this is false.
  const isChatDraft = useMemo(
    () => ownTab?.isChat === true && !hasPersistedConversation,
    [ownTab, hasPersistedConversation]
  )

  // Expose the runtime session key to the tab so the aux panel (Diff sidebar)
  // can look up live turns even before the DB conversation is created.
  useEffect(() => {
    if (effectiveConversationId !== conversationId) {
      setTabRuntimeConversationId(tabId, effectiveConversationId)
    }
  }, [
    tabId,
    effectiveConversationId,
    conversationId,
    setTabRuntimeConversationId,
  ])

  // Clear pendingCleanup when tab is (re)opened
  useEffect(() => {
    setPendingCleanup(effectiveConversationId, false)
  }, [effectiveConversationId, setPendingCleanup])

  const latestReloadSignal = useRef(reloadSignal)
  const pendingReloadState = useRef<{
    signal: number
    sawLoading: boolean
  } | null>(null)
  const dbConvIdRef = useRef<number | null>(conversationId)
  const mountedRef = useRef(true)
  const selectedAgentRef = useRef(selectedAgent)
  const createConversationPendingRef = useRef(false)
  // Single-flight guard for the eager scratch-dir prepare (on chat-mode select).
  const prepareChatDirPendingRef = useRef(false)
  const [chatDirRetry, setChatDirRetry] = useState(0)
  const sessionIdRef = useRef<string | null>(null)
  const syncCancelRef = useRef<(() => void) | null>(null)
  const messageScrollPositionRef = useRef<MessageScrollPosition | null>(null)
  useInactiveConversationHistory({
    conversationId: effectiveConversationId,
    visible: isVisible && isDocumentVisible,
    scrollPositionRef: messageScrollPositionRef,
  })

  useEffect(() => {
    dbConvIdRef.current = dbConversationId
    if (
      dbConversationId != null &&
      dbConversationId !== effectiveConversationId
    ) {
      setDbConversationId(effectiveConversationId, dbConversationId)
    }
  }, [dbConversationId, effectiveConversationId, setDbConversationId])

  useEffect(() => {
    selectedAgentRef.current = selectedAgent
  }, [selectedAgent])

  useEffect(() => {
    if (conversationId != null || selectedAgent === draftAgentType) return
    setDraftAgentType(selectedAgent)
    setModeId(getSavedModeId(selectedAgent))
    setDraftConfigValues(
      getSavedPrefsForConnect(selectedAgent).configValues ?? {}
    )
    setDraftAgentFromFallback(tabId, selectedAgent)
  }, [
    conversationId,
    draftAgentType,
    selectedAgent,
    setDraftAgentFromFallback,
    tabId,
  ])

  // Eagerly create the chat-mode scratch dir the moment this becomes an unbound
  // chat draft, so the ACP connection can spawn at a real cwd BEFORE the first
  // send — picking "no-folder mode" no longer leaves the agent unconnected.
  // Filesystem-only (writes no DB rows), so the lazy-conversation invariant
  // holds; the first send reuses this dir via createChatConversation(existingDir),
  // keeping the connection's cwd put across the bind. Single-flight and
  // self-disarming: once workingDir lands the guard flips false. openChatModeTab
  // clears workingDir on re-entry, so a fresh dir is prepared each time.
  useEffect(() => {
    if (!isActive || !isChatDraft || workingDir?.trim()) return
    if (prepareChatDirPendingRef.current) return
    prepareChatDirPendingRef.current = true
    void (async () => {
      try {
        const res = { path: await ensureDraftPluginWorkspace(tabId) }
        if (mountedRef.current) {
          setChatDraftWorkingDir(tabId, res.path)
        }
      } catch (e) {
        // The connection needs this scratch dir before queued messages can flush.
        // 通过通知保留失败反馈，避免消息队列无声停滞。
        console.error("[ConversationTabView] prepare chat dir:", e)
        if (mountedRef.current) {
          toast.error(tWelcome("prepareSessionFailed"))
        }
      } finally {
        prepareChatDirPendingRef.current = false
      }
    })()
  }, [
    isActive,
    isChatDraft,
    workingDir,
    tabId,
    setChatDraftWorkingDir,
    tWelcome,
    chatDirRetry,
  ])

  // Sync the agentType prop into draftAgentType for draft tabs. The prop
  // changes when openNewConversationTab re-points an existing draft at a
  // different folder's default agent (or when any other external mutation
  // updates tab.agentType). Without this mirror, the local draftAgentType
  // would stay frozen at its mount value and the UI/connection would not
  // follow. Persisted conversations read agentType directly from the prop
  // via selectedAgent, so they are unaffected.
  useEffect(() => {
    if (conversationId != null) return
    if (agentType === selectedAgentRef.current) return
    setDraftAgentType(agentType)
    setModeId(getSavedModeId(agentType))
    setDraftConfigValues(getSavedPrefsForConnect(agentType).configValues ?? {})
  }, [agentType, conversationId])

  const {
    detail,
    loading: detailLoading,
    error: detailError,
    acpLoadError,
  } = useConversationDetail(effectiveConversationId, {
    enabled: isVisible && isDocumentVisible,
    newlyCreatedId: createdConversationId,
  })
  const pluginPreparedDraft =
    preparedPluginConversationId != null &&
    pluginDraftVisible({
      tabId,
      conversationId: dbConversationId,
      sent: hasSentMessage,
      hasTurns: Boolean(detail?.turns.length),
    })

  // Subscribe to only the fields this panel actually reads from its runtime
  // session — NOT the whole session object. The live-message sink rewrites the
  // session object on every streaming batch (~60/s, via SET_LIVE_MESSAGE); a
  // whole-object selector here would re-render this keep-alive panel (and the
  // composer subtree it wraps) on every streaming token, even though none of
  // these scalar fields change mid-stream. `useShallow` keeps the returned slice
  // reference-stable across batches, so the panel re-renders only when one of
  // them actually changes. (message-list-view subscribes to the session's
  // liveMessage separately to render the live stream.)
  const {
    sessionStats: effectiveSessionStats,
    externalId: runtimeExternalId,
    syncState: runtimeSyncState,
    hasLiveResponseContent,
  } = useConversationRuntimeStore(
    useShallow((s) => {
      const session = s.byConversationId.get(effectiveConversationId)
      return {
        sessionStats: session?.sessionStats ?? null,
        externalId: session?.externalId ?? null,
        syncState: session?.syncState ?? "idle",
        hasLiveResponseContent: Boolean(session?.liveMessage?.content.length),
      }
    })
  )

  useEffect(() => {
    if (!isActive) return
    setSessionStats(effectiveSessionStats)
  }, [effectiveSessionStats, isActive, setSessionStats])

  // Two-source resolution for the session id passed to acp_connect:
  //   1. detail.summary.external_id — available after loading persisted history.
  //   2. runtimeExternalId — populated when SessionStarted fires, so a new tab
  //      can reconnect before its persisted identity is available.
  const externalId =
    detail?.summary.external_id ?? runtimeExternalId ?? undefined
  // For persisted conversations opened from the sidebar, wait until the
  // session's external_id has been resolved before auto-connecting.
  // Otherwise the auto-connect effect fires with sessionId=undefined and
  // the backend falls back to session/new, orphaning the historical
  // context. This applies to every Agent: a non-resumable Agent may still have
  // a live connection to attach to, but must never receive session/new as a
  // silent replacement for historical context.
  const awaitingHistoricalSessionId = hasPersistedConversation && detailLoading
  // 本地星河随应用内置；首次目录刷新仍在联网时，先走已有连接入口的
  // 安装、启用和启动权限校验。登录/空间未确定时不提前发起失败的连接。
  const canStartDraft =
    accountStatus === "authenticated" &&
    !accountProfile?.workspace_pending &&
    ((agentsLoaded && usableAgentCount > 0) ||
      (!agentsLoaded && selectedAgent === "codex" && isLocalDesktop()))
  const canAutoConnect =
    (hasPersistedConversation || canStartDraft) &&
    !awaitingHistoricalSessionId &&
    !(hasPersistedConversation && detailError) &&
    !(hasPersistedConversation && acpLoadError)
  const draftStorageKey = useMemo(() => {
    if (dbConversationId != null && !pluginPreparedDraft) {
      return buildConversationDraftStorageKey(dbConversationId)
    }
    return buildNewConversationDraftStorageKey(tabId)
  }, [dbConversationId, pluginPreparedDraft, tabId])
  useEffect(() => {
    if (dbConversationId == null) {
      adoptLegacyNewConversationDraft(draftStorageKey)
    }
  }, [dbConversationId, draftStorageKey])
  const [hasUnsavedDraft, setHasUnsavedDraft] = useState(false)
  const [hasEphemeralDraft, setHasEphemeralDraft] = useState(false)
  useEffect(
    () =>
      subscribeMessageInputDraftPresence(draftStorageKey, setHasUnsavedDraft),
    [draftStorageKey]
  )
  // Use the per-tab workingDir (derived from the tab's own folderId by the
  // parent) rather than the active folder's path — otherwise switching tabs
  // briefly exposes the previous folder's path to the ACP auto-connect
  // effect, and the connection sticks with the wrong cwd.
  const workingDirForConnection = workingDir ?? folder?.path

  const {
    conn,
    autoConnectError,
    ensureConnected: ensureLifecycleConnected,
    reconnect,
    handleFocus: handleLifecycleFocus,
    handleSend: lifecycleSend,
    handleSetConfigOption,
    handleCancel: cancelCurrentTurn,
    handleRespondPermission,
  } = useConnectionLifecycle({
    contextKey: tabId,
    agentType: selectedAgent,
    isActive: isActive && isDocumentVisible && canAutoConnect,
    canConnect: canAutoConnect,
    workingDir: workingDirForConnection,
    sessionId: dbConversationId != null ? externalId : undefined,
    // Drives cross-client viewer discovery: when another client is already
    // live on this conversation, attach to its connection instead of spawning.
    conversationId: dbConversationId ?? undefined,
    attachOnlyOnActivate:
      hasPersistedConversation &&
      selectedAgent !== "codex" &&
      selectedAgent !== "claude_code",
    isTransientUnmount: useCallback(
      () => isReparentUnmount(useTabStore.getState(), tabId, groupId),
      [groupId, tabId]
    ),
    // 模型切换仍需阻止发送，但连接/选择器初始化必须可见，避免重连
    // 期间界面像是没有响应。
    silentReconnect: false,
    preferredConfigValues: draftConfigValues.model
      ? draftConfigValues
      : undefined,
  })
  const retryChatDirectory = useCallback(() => {
    if (!isChatDraft || workingDir?.trim()) return false
    // 失败后由下一次聚焦或发送触发重试，避免无界自动重试。
    if (!prepareChatDirPendingRef.current) setChatDirRetry((value) => value + 1)
    return true
  }, [isChatDraft, workingDir])
  const ensureConnected = useCallback(async () => {
    if (retryChatDirectory()) return
    await ensureLifecycleConnected()
  }, [retryChatDirectory, ensureLifecycleConnected])
  const handleFocus = useCallback(() => {
    if (!retryChatDirectory()) handleLifecycleFocus()
  }, [retryChatDirectory, handleLifecycleFocus])
  const {
    status: connStatus,
    sessionId: connSessionId,
    cancel: stopPrompt,
  } = conn
  const stoppingConnection = useRef<{ id: string } | null>(null)
  const handleCancel = useCallback(() => {
    const id = conn.connectionId
    if (!id || conn.agentType !== "codex" || connStatus !== "prompting") {
      cancelCurrentTurn()
      return
    }
    // Web 下新输入可能比停止请求更早到达宿主。此时只能排到下一轮。
    if (stoppingConnection.current?.id === id) return
    const stop = { id }
    stoppingConnection.current = stop
    void stopPrompt().catch((error: unknown) => {
      if (stoppingConnection.current !== stop) return
      stoppingConnection.current = null
      toast.error(toErrorMessage(error))
    })
  }, [
    cancelCurrentTurn,
    conn.agentType,
    conn.connectionId,
    connStatus,
    stopPrompt,
  ])
  const canResumeOffline = Boolean(
    dbConversationId &&
    externalId &&
    canAutoConnect &&
    workingDirForConnection?.trim() &&
    (connStatus === null ||
      connStatus === "connecting" ||
      connStatus === "disconnected" ||
      connStatus === "error")
  )
  useEffect(() => {
    if (
      !isActive ||
      !isDocumentVisible ||
      !conn.selectorsReady ||
      conn.status !== "connected" ||
      runtimeSyncState !== "idle" ||
      conn.isViewer
    )
      return
    const isChat = ownTab?.isChat || folder?.kind === "chat"
    if (!isChat && !workingDirForConnection) return
    // 预热的是下一张草稿。与领取工作目录和首次连接共用新会话偏好，避免带入本轮模型。
    return scheduleAcpPreparation({
      agentType: selectedAgent,
      workingDir: isChat ? undefined : workingDirForConnection,
    })
  }, [
    isActive,
    isDocumentVisible,
    conn.selectorsReady,
    conn.status,
    runtimeSyncState,
    conn.isViewer,
    selectedAgent,
    modeId,
    draftConfigValues,
    workingDirForConnection,
    ownTab?.isChat,
    folder?.kind,
  ])
  const sideScope = `${conn.connectionId ?? ""}:${connSessionId ?? ""}`
  const [pendingSideInject, setPendingSideInject] = useState<{
    scope: string
    content: ComposerInjectContent
  } | null>(null)
  const sideInject =
    pendingSideInject?.scope === sideScope ? pendingSideInject.content : null
  const consumeSideInject = useCallback(() => setPendingSideInject(null), [])
  const brandFeatures = useBrandVisibility()
  const eligibleAgent =
    !conn.isViewer &&
    (selectedAgent === "claude_code" || selectedAgent === "codex")
  const sideEligible = eligibleAgent && brandFeatures("side-question")
  const sideQuestion = useSideQuestion(
    conn.connectionId,
    connSessionId,
    sideEligible
  )
  const verificationEntries = useConversationVerifications(
    brandFeatures("side-question") ? dbConversationId : null,
    connSessionId ?? externalId,
    sideQuestion.entries
  )
  useNativePromptSuggestion({
    connectionId: conn.connectionId,
    sessionId: connSessionId,
    enabled: eligibleAgent && brandFeatures("suggest") && isVisible,
    receive: (text) =>
      setPendingSideInject((pending) =>
        pending && !pending.content.suggestion
          ? pending
          : {
              scope: sideScope,
              content: { text, suggestion: true },
            }
      ),
  })
  const features = useTranslations("ConversationFeatures")
  const {
    ask: askSide,
    setOpen: setSideOpen,
    discuss: discussSelection,
  } = sideQuestion
  const selectForSide = useCallback(
    (text: string, verify: boolean, source?: ReplyAnchor) => {
      if (verify && source) {
        if (
          !askSide(features("verifyPrompt", { quote: text }), "verification", {
            source,
            quote: text,
          })
        )
          toast.error(
            features(sideQuestion.running ? "sideBusy" : "checkUnavailable")
          )
      } else {
        discussSelection(text, source)
      }
    },
    [askSide, discussSelection, features, sideQuestion.running]
  )
  useEffect(() => {
    setPendingSideInject((pending) =>
      pending?.scope === sideScope ? pending : null
    )
  }, [sideScope])
  const isSilentModelSwitch = modelReapplyAttempt !== null
  const pendingPromptRecoveryRef = useRef<PendingPromptRecovery | null>(null)
  const [dismissedContinuationGeneration, setDismissedContinuationGeneration] =
    useState<number | null>(null)
  const visibleAutoContinuation =
    conn.isViewer ||
    conn.autoContinuation?.source_generation === dismissedContinuationGeneration
      ? null
      : conn.autoContinuation
  const pendingDraftKey = queuedInputDraftKey({
    userId:
      accountStatus === "authenticated" && !accountProfile?.workspace_pending
        ? accountProfile?.user_id
        : null,
    orgCode: accountProfile?.org_code,
    conversationId: dbConversationId,
    sessionId: externalId,
    agentType: selectedAgent,
  })
  const reportDraftStorageError = useCallback(() => {
    toast.error(tAgentInput("localDraftFailed"))
  }, [tAgentInput])
  const messageQueue = useMessageQueue(pendingDraftKey, reportDraftStorageError)
  const {
    queue: msgQueue,
    enqueue: mqEnqueue,
    moveToFront: mqMoveToFront,
    contains: mqContains,
    enqueueAgentInput: mqEnqueueAgentInput,
    requeueItemFront: mqRequeueItemFront,
    getQueueLength: mqGetQueueLength,
    dequeue: mqDequeue,
    remove: mqRemove,
    reorder: mqReorder,
    updateItem: mqUpdateItem,
    editingItemId: mqEditingItemId,
    startEditing: mqStartEditing,
    cancelEditing: mqCancelEditing,
  } = messageQueue
  const { behavior: queueBehavior, setBehavior: setQueueBehavior } =
    useMessageQueuePreference()

  const showSubmittedMessage = useCallback(() => {
    setHasSentMessage(true)
    setSendSignal((prev) => prev + 1)
  }, [])

  const queueBeforeReady = useCallback(
    (draft: PromptDraft, modeId: string | null) => {
      if (
        !pendingDraftKey ||
        draft.skillPackage ||
        usePluginComposerContext.getState().entries[tabId]?.deferred
      ) {
        mqEnqueue(draft, modeId)
      } else {
        try {
          // 等配置生效后才交给原会话的发件箱，避免旧连接提前取走消息。
          mqEnqueueAgentInput(newQueuedInputId(), draft, modeId, "queue")
        } catch {
          reportDraftStorageError()
          return false
        }
      }
      showSubmittedMessage()
      return true
    },
    [
      mqEnqueue,
      mqEnqueueAgentInput,
      pendingDraftKey,
      reportDraftStorageError,
      showSubmittedMessage,
      tabId,
    ]
  )

  const rememberSubmittedDraft = useCallback(
    (draft: PromptDraft, modeId?: string | null) => {
      if (!conn.connectionId || conn.isViewer) return
      pendingPromptRecoveryRef.current = {
        connectionId: conn.connectionId,
        draft,
        modeId: modeId ?? null,
        requeued: false,
      }
    },
    [conn.connectionId, conn.isViewer]
  )

  const handlePromptRecoveryEvent = useCallback(
    (envelope: EventEnvelope) => {
      if (envelope.connection_id !== conn.connectionId) return
      const pending = pendingPromptRecoveryRef.current

      if (envelope.type === "turn_complete") {
        stoppingConnection.current = null
        // React 可将短回合的 prompting 和 connected 合并为一次渲染。
        // 结束事件必须释放本地发送门闩，即使状态边沿没有单独渲染。
        if (
          getRuntimeSession(effectiveConversationId)?.syncState ===
          "awaiting_persist"
        ) {
          completeTurn(effectiveConversationId)
        }
        if (pending?.connectionId === envelope.connection_id) {
          pendingPromptRecoveryRef.current = null
        }
        return
      }
      if (
        envelope.type === "status_changed" &&
        envelope.status === "disconnected"
      ) {
        stoppingConnection.current = null
        pendingPromptRecoveryRef.current = null
        return
      }
      if (envelope.type !== "error" || !pending || pending.requeued) {
        return
      }

      const requiresExplicitRetry =
        isInsufficientBalanceError(envelope.message, envelope.code) ||
        envelope.code === "prompt_stall_disconnect"
      if (!requiresExplicitRetry) return

      pending.requeued = true
      mqEnqueue(pending.draft, pending.modeId, { blocked: true })
    },
    [conn.connectionId, mqEnqueue, effectiveConversationId, completeTurn]
  )

  useAcpEvent(handlePromptRecoveryEvent)
  const msgQueueLength = msgQueue.length
  const msgQueueHeadId = msgQueue[0]?.id
  const msgQueueHeadBlocked = msgQueue[0]?.blocked
  const stagedHead = Boolean(
    msgQueueHeadId && isQueuedInputDraft(msgQueueHeadId)
  )
  const {
    pending: outboxFlushPending,
    confirm: confirmQueuedInput,
    submit: submitQueuedInput,
  } = useQueuedInputSubmission()
  const [locallyAcceptedInputs, setLocallyAcceptedInputs] = useState<
    AgentInputItem[]
  >([])
  const pendingInputAckIdsRef = useRef(new Set<string>())
  const settledInputBeforeAckRef = useRef(new Set<string>())
  const visibleAgentInputs = useMemo(() => {
    const byId = new Map<string, AgentInputItem>()
    for (const item of locallyAcceptedInputs) {
      if (item.conversation_id === dbConversationId) byId.set(item.id, item)
    }
    for (const item of conn.agentInputs) {
      if (item.conversation_id === dbConversationId) byId.set(item.id, item)
    }
    return [...byId.values()].sort(
      (left, right) =>
        left.sort_index - right.sort_index ||
        left.created_at.localeCompare(right.created_at) ||
        left.id.localeCompare(right.id)
    )
  }, [conn.agentInputs, dbConversationId, locallyAcceptedInputs])
  const recordLocalAcceptedInputs = useCallback(
    (items: AgentInputItem[]) => {
      setLocallyAcceptedInputs((current) => {
        const byId = new Map(current.map((item) => [item.id, item]))
        const connectionInputIds = new Set(
          conn.agentInputs.map((item) => item.id)
        )
        for (const item of items) {
          if (!byId.has(item.id) && !connectionInputIds.has(item.id)) {
            byId.set(item.id, item)
          }
        }
        return [...byId.values()]
      })
    },
    [conn.agentInputs]
  )
  const syncLocalAcceptedInput = useCallback((item: AgentInputItem) => {
    setLocallyAcceptedInputs((current) => [
      ...current.filter((existing) => existing.id !== item.id),
      item,
    ])
  }, [])
  const forgetAcceptedAgentInput = useCallback((id: string) => {
    if (pendingInputAckIdsRef.current.has(id)) {
      settledInputBeforeAckRef.current.add(id)
    }
    setLocallyAcceptedInputs((current) =>
      current.some((item) => item.id === id)
        ? current.filter((item) => item.id !== id)
        : current
    )
  }, [])
  const acknowledgeQueuedInput = useCallback(
    (id: string) => {
      confirmQueuedInput(id)
      // 超时后回执仍可能到达。只撤回同一编号的本地副本，不触碰后续输入。
      if (isQueuedInputDraft(id) && mqContains(id)) mqRemove(id)
    },
    [confirmQueuedInput, mqContains, mqRemove]
  )
  useEffect(() => {
    if (!msgQueueLength && !outboxFlushPending) return
    if (conn.pendingUserMessage)
      acknowledgeQueuedInput(conn.pendingUserMessage.messageId)
    for (const input of visibleAgentInputs) acknowledgeQueuedInput(input.id)
  }, [
    acknowledgeQueuedInput,
    conn.pendingUserMessage,
    msgQueueLength,
    outboxFlushPending,
    visibleAgentInputs,
  ])
  const connStatusRef = useRef(connStatus)
  useEffect(() => {
    connStatusRef.current = connStatus
  }, [connStatus])
  const isViewerRef = useRef(conn.isViewer)
  useEffect(() => {
    isViewerRef.current = conn.isViewer
  }, [conn.isViewer])
  // A connection id exists before ACP Initialize/session setup finishes, but it
  // is not a safe direct-send target yet. Keep the composer instant by routing
  // early submits through the durable/local queue; only a fully attached
  // session may take the low-latency direct path.
  const connectionReady = canConnectionAcceptPrompt({
    connectionId: conn.connectionId,
    status: connStatus,
    connectedAgentType: conn.agentType,
    intendedAgentType: selectedAgent,
    connectedWorkingDir: conn.connectedWorkingDir,
    intendedWorkingDir: workingDirForConnection,
    sessionId: conn.sessionId,
    selectorsReady: conn.selectorsReady,
  })
  const promptConnectionReady = canConnectionSendPrompt({
    connectionId: conn.connectionId,
    status: connStatus,
    connectedAgentType: conn.agentType,
    intendedAgentType: selectedAgent,
    connectedWorkingDir: conn.connectedWorkingDir,
    intendedWorkingDir: workingDirForConnection,
    sessionId: conn.sessionId,
  })
  const promptConnectionReadyRef = useRef(promptConnectionReady)
  useEffect(() => {
    promptConnectionReadyRef.current = promptConnectionReady
  }, [promptConnectionReady])
  const canFork =
    connectionReady &&
    !conn.isViewer &&
    mqEditingItemId == null &&
    hasPersistedConversation &&
    conn.supportsFork &&
    !outboxFlushPending &&
    !visibleAgentInputs.some((item) =>
      ["waiting", "dispatching", "fallback_queued"].includes(item.status)
    )
  const appliedForkSession = useRef<string | null>(null)
  const switchToFork = useCallback(
    (sessionId: string) => {
      if (appliedForkSession.current === sessionId) return
      appliedForkSession.current = sessionId
      sessionIdRef.current = sessionId
      syncCancelRef.current?.()
      syncCancelRef.current = null
      messageScrollPositionRef.current = null
      removeConversation(effectiveConversationId)
      setDbConversationId(effectiveConversationId, dbConversationId)
      setExternalId(effectiveConversationId, sessionId)
    },
    [
      effectiveConversationId,
      dbConversationId,
      removeConversation,
      setDbConversationId,
      setExternalId,
    ]
  )
  const onSessionForked = useCallback(
    (result: ForkResult) => {
      switchToFork(result.forkedSessionId)
      refetchDetail(effectiveConversationId, { preserveLive: true })
      pinTab(tabId)
      refreshConversations()
    },
    [
      switchToFork,
      refetchDetail,
      effectiveConversationId,
      pinTab,
      tabId,
      refreshConversations,
    ]
  )
  const {
    fork,
    pending: forkPending,
    pendingRef: forkPendingRef,
    pendingMessageId: forkPendingMessageId,
  } = useSessionFork({
    connectionId: conn.connectionId,
    conversationId: dbConversationId,
    folderId,
    canFork,
    getQueueLength: mqGetQueueLength,
    onForked: onSessionForked,
  })
  // session_started 先于新分支的用户回显和回复，操作完成时可能两者都已到达。
  useAcpEvent(
    useCallback(
      (event: EventEnvelope) => {
        if (
          forkPendingRef.current &&
          event.type === "session_started" &&
          event.connection_id === conn.connectionId
        )
          switchToFork(event.session_id)
      },
      [conn.connectionId, forkPendingRef, switchToFork]
    )
  )
  // Present "connecting" to the composer while the session or selectors are
  // still settling. The composer remains usable and the send handler queues
  // submissions until this tab's connection is fully attached.
  const modelAvailability = useModelAvailability()
  const fixedOptions = useMemo(() => {
    void catalogVersion
    void modelAvailability
    return getFixedAgentOptions(
      selectedAgent,
      draftConfigValues,
      tConfig as unknown as SessionConfigTranslator
    )
  }, [
    selectedAgent,
    draftConfigValues,
    tConfig,
    catalogVersion,
    modelAvailability,
  ])
  const connectionModes = useMemo(
    () => fixedOptions.modes?.available_modes ?? [],
    [fixedOptions.modes]
  )
  // 列表由 SDK 配置与缓存目录决定；ACP 只负责应用确认，不阻塞或裁剪显示。
  const connectionConfigOptions = fixedOptions.config_options
  const handleContextWindowError = useCallback(
    (values: Record<string, string>, error: unknown) => {
      setDraftConfigValues((current) => ({
        ...current,
        ...values,
      }))
      const model = draftConfigValues.model
      if (model)
        for (const [configId, value] of Object.entries(values))
          saveModelConfigPreference(selectedAgent, model, configId, value)
      console.error("[ConversationTabView] context window apply failed", {
        agentType: selectedAgent,
        model,
        values,
        error,
      })
      toast.error(tConfig("modelPicker.contextFailed"))
    },
    [draftConfigValues.model, selectedAgent, tConfig]
  )
  const {
    blocked: contextWindowPending,
    retry: retryContextWindow,
    failed: contextFailed,
  } = useContextWindowSync({
    connection: conn,
    desired: connectionConfigOptions.filter((option) =>
      isContextBudgetConfigId(option.id)
    ),
    ready: connectionReady && !modelReapplyAttempt,
    values: draftConfigValues,
    conversationId: dbConversationId ?? undefined,
    onError: handleContextWindowError,
  })
  const composerConnStatus = isSilentModelSwitch
    ? "connected"
    : connStatus === "connected" &&
        (!promptConnectionReady || contextWindowPending)
      ? "connecting"
      : connStatus
  const modelRefreshPendingRef = useRef<Promise<unknown> | null>(null)
  const handleModelListOpen = useCallback(() => {
    if (modelRefreshPendingRef.current) return
    const refresh = refreshFixedAgentOptions(selectedAgent)
      .then(() => setCatalogVersion((version) => version + 1))
      .catch((error: unknown) => {
        console.warn("[ConversationTabView] model catalog refresh failed", {
          agentType: selectedAgent,
          error,
        })
      })
      .finally(() => {
        modelRefreshPendingRef.current = null
      })
    modelRefreshPendingRef.current = refresh
  }, [selectedAgent])
  const selectorMismatchSignatureRef = useRef("")
  useEffect(() => {
    if (!conn.selectorsReady) return
    const mismatches = compareSessionControlInventory({
      fixedModes: fixedOptions.modes,
      liveModes: conn.modes,
      fixedConfig: fixedOptions.config_options,
      liveConfig: conn.configOptions,
    })
    const signature = JSON.stringify(mismatches)
    if (signature === selectorMismatchSignatureRef.current) return
    selectorMismatchSignatureRef.current = signature
    if (mismatches.length === 0) return
    console.warn("[ConversationTabView] static selector contract mismatch", {
      agentType: selectedAgent,
      connectionId: conn.connectionId,
      mismatches,
    })
  }, [
    conn.configOptions,
    conn.connectionId,
    conn.modes,
    conn.selectorsReady,
    fixedOptions.config_options,
    fixedOptions.modes,
    selectedAgent,
  ])
  const canReconcileModelConfig =
    hasManagedGatewayModelProjection(selectedAgent) &&
    (dbConversationId != null || modelAvailabilityStatus() !== "loading") &&
    hasAuthoritativeFixedAgentOptions(selectedAgent)
  useEffect(() => {
    if (
      !canReconcileModelConfig ||
      conn.connectionId ||
      dbConversationId != null
    )
      return
    const next = reconcileConversationConfigValues(
      fixedOptions,
      draftConfigValues
    )
    if (next === draftConfigValues) return
    setDraftConfigValues(next)
    replaceConfigPreferences(selectedAgent, next)
  }, [
    canReconcileModelConfig,
    conn.connectionId,
    dbConversationId,
    draftConfigValues,
    fixedOptions,
    selectedAgent,
  ])
  const connectionCommands = useMemo(
    () => conn.availableCommands ?? [],
    [conn.availableCommands]
  )
  const persistedConversationModelRef = useRef<{
    conversationId: number
    model: string | null
  } | null>(null)
  const modelPersistenceChainRef = useRef<Promise<void>>(Promise.resolve())
  useEffect(() => {
    if (dbConversationId == null || !detail) return
    persistedConversationModelRef.current = {
      conversationId: dbConversationId,
      model: detail.summary.model?.trim() || null,
    }
  }, [dbConversationId, detail])
  const persistConfirmedModel = useCallback(
    (model: string, conversationId = dbConvIdRef.current) => {
      const normalized = model.trim()
      if (!normalized || conversationId == null) return Promise.resolve()
      const write = modelPersistenceChainRef.current
        .catch(() => {})
        .then(async () => {
          const current = persistedConversationModelRef.current
          if (
            current?.conversationId === conversationId &&
            current.model === normalized
          ) {
            return
          }
          await updateConversationModel(conversationId, normalized)
          persistedConversationModelRef.current = {
            conversationId,
            model: normalized,
          }
        })
      modelPersistenceChainRef.current = write
      return write
    },
    []
  )
  const sessionModelSeedScopeRef = useRef<string | null>(null)
  const sessionModelSeedTargetRef = useRef<string | null>(null)
  const liveModelOption = conn.configOptions?.find(isModelConfigOption)
  const fixedModelOption = fixedOptions.config_options.find(isModelConfigOption)
  const setDraftModel = useCallback(
    (model: string) => {
      const reasoning = resolveModelReasoningConfig(
        selectedAgent,
        fixedOptions.config_options,
        model
      )
      const saved = getSavedModelConfigPreferences(selectedAgent)[model]
      setDraftConfigValues((current) => {
        const next: Record<string, string> = {
          ...current,
          model,
          [CONTEXT_WINDOW_CONFIG_ID]:
            saved?.[CONTEXT_WINDOW_CONFIG_ID] ?? "auto",
          [COMPACTION_THRESHOLD_CONFIG_ID]:
            saved?.[COMPACTION_THRESHOLD_CONFIG_ID] ?? "auto",
        }
        if (reasoning?.value) next[reasoning.configId] = reasoning.value
        else if (reasoning) delete next[reasoning.configId]
        return next
      })
    },
    [selectedAgent, fixedOptions.config_options]
  )
  // 空白草稿可能已完成预热。只有明确的手选或历史会话可以优先于设置页。
  const draftChoices = useMemo(() => {
    if (dbConversationId != null || !canReconcileModelConfig) return null
    return (fixedModelOption?.kind.options ?? []).filter(({ value }) =>
      modelEnabled("chat", value)
    )
  }, [dbConversationId, canReconcileModelConfig, fixedModelOption])
  const preferredChat = defaultModelFor("chat")?.toLowerCase()
  const configuredDefault = draftChoices?.find(
    ({ value }) => value.toLowerCase() === preferredChat
  )?.value
  const [appliedDefault, setAppliedDefault] = useState<string>()
  // 切回自动选择时，草稿和首条消息同时改用目录首个可用项。
  const draftDefault =
    configuredDefault ??
    (appliedDefault && appliedDefault === draftConfigValues.model
      ? draftChoices?.[0]?.value
      : undefined)
  useEffect(() => {
    if (
      dbConversationId != null ||
      requestedModel !== null ||
      manualModelSelectionRef.current !== null ||
      (hasManagedGatewayModelProjection(selectedAgent) && !draftChoices)
    )
      return
    const live = conn.selectorsReady ? liveModelOption : undefined
    if (!draftDefault && !live) return
    const choices = draftChoices ?? live?.kind.options
    const selected = draftConfigValues.model
    const actual = live?.kind.current_value
    const target =
      draftDefault ??
      choices?.find(({ value }) => value === selected)?.value ??
      choices?.find(({ value }) => value === actual)?.value ??
      choices?.[0]?.value
    if (appliedDefault !== configuredDefault)
      setAppliedDefault(configuredDefault)
    if (
      !target ||
      failedModel === target ||
      (selected === target && (!live || actual === target))
    )
      return
    console.info("[ConversationTabView] resolved new session model", {
      agentType: selectedAgent,
      runtimeModel: actual,
      model: target,
      configured: Boolean(configuredDefault),
    })
    if (selected !== target) {
      if (draftDefault) setDraftModel(target)
      else setDraftConfigValues((current) => ({ ...current, model: target }))
    }
    updateRequestedModel(live && actual !== target ? target : null)
    setFailedModel(null)
  }, [
    appliedDefault,
    configuredDefault,
    conn.selectorsReady,
    dbConversationId,
    draftChoices,
    draftConfigValues.model,
    draftDefault,
    failedModel,
    liveModelOption,
    requestedModel,
    selectedAgent,
    setDraftModel,
    updateRequestedModel,
  ])
  useEffect(() => {
    if (
      dbConversationId == null ||
      !detail ||
      !conn.connectionId ||
      !conn.selectorsReady ||
      !canReconcileModelConfig ||
      liveModelOption?.kind.type !== "select" ||
      fixedModelOption?.kind.type !== "select"
    ) {
      return
    }
    const scope = `${dbConversationId}:${conn.connectionId}`
    if (sessionModelSeedScopeRef.current === scope) return
    sessionModelSeedScopeRef.current = scope
    // 用户可能已在连接完成前选择模型，历史回填不能覆盖该选择。
    if (
      requestedModelRef.current !== null ||
      manualModelSelectionRef.current !== null
    )
      return
    const savedModel = detail.summary.model?.trim()
    const savedModelConfirmed = Boolean(
      savedModel &&
      fixedModelOption.kind.options.some(
        (option) => option.value === savedModel
      ) &&
      liveModelOption.kind.options.some((option) => option.value === savedModel)
    )
    const target = savedModelConfirmed
      ? savedModel!
      : liveModelOption.kind.current_value
    const reasoning = resolveModelReasoningConfig(
      selectedAgent,
      fixedOptions.config_options,
      target
    )
    sessionModelSeedTargetRef.current = target
    setDraftConfigValues((current) => {
      const next: Record<string, string> = {
        ...current,
        model: target,
        [CONTEXT_WINDOW_CONFIG_ID]:
          conn.configOptions?.find(
            (option) => option.id === CONTEXT_WINDOW_CONFIG_ID
          )?.kind.current_value ??
          getSavedModelConfigPreferences(selectedAgent)[target]?.[
            CONTEXT_WINDOW_CONFIG_ID
          ] ??
          "auto",
        [COMPACTION_THRESHOLD_CONFIG_ID]:
          conn.configOptions?.find(
            (option) => option.id === COMPACTION_THRESHOLD_CONFIG_ID
          )?.kind.current_value ??
          getSavedModelConfigPreferences(selectedAgent)[target]?.[
            COMPACTION_THRESHOLD_CONFIG_ID
          ] ??
          "auto",
      }
      if (reasoning?.value) next[reasoning.configId] = reasoning.value
      return next
    })
    setFailedModel(null)
    updateRequestedModel(
      liveModelOption.kind.current_value === target ? null : target
    )
    if (liveModelOption.kind.current_value === target) {
      void persistConfirmedModel(target, dbConversationId).catch((error) => {
        console.error("[ConversationTabView] persist confirmed model failed", {
          conversationId: dbConversationId,
          model: target,
          error,
        })
      })
    }
  }, [
    canReconcileModelConfig,
    conn.connectionId,
    conn.configOptions,
    conn.selectorsReady,
    dbConversationId,
    detail,
    fixedModelOption,
    fixedOptions.config_options,
    liveModelOption,
    persistConfirmedModel,
    selectedAgent,
    updateRequestedModel,
  ])
  const modelSelectionRef = useRef({
    connectionId: conn.connectionId,
    agentType: selectedAgent,
    target: draftConfigValues.model,
    actual: liveModelOption?.kind.current_value,
  })
  useEffect(() => {
    modelSelectionRef.current = {
      connectionId: conn.connectionId,
      agentType: selectedAgent,
      target: draftConfigValues.model,
      actual: liveModelOption?.kind.current_value,
    }
  }, [
    conn.connectionId,
    selectedAgent,
    draftConfigValues.model,
    liveModelOption,
  ])
  // 受管模型切换先交给本地网关，独立的窗口配置变更仍由原有预算同步处理。
  const gatewayModelSwitch =
    (selectedAgent === "codex" || selectedAgent === "claude_code") &&
    conn.modelSwitchCapability === "interactive" &&
    conn.selectorsReady &&
    !conn.isViewer &&
    !conn.isDelegationChild
  const restartForModel = Boolean(
    requestedModel &&
    requestedModel === draftConfigValues.model &&
    liveModelOption &&
    liveModelOption.kind.current_value !== requestedModel &&
    conn.modelSwitchCapability === "interactive" &&
    !conn.isViewer &&
    !conn.isDelegationChild &&
    contextWindowPending &&
    !gatewayModelSwitch
  )
  const configSyncPendingRef = useRef(new Set<string>())
  const handleModelSwitchFailure = useCallback(
    (target: string, error?: unknown) => {
      const selection = modelSelectionRef.current
      if (
        selection.target !== target ||
        selection.actual === target ||
        (requestedModelRef.current !== null &&
          requestedModelRef.current !== target)
      ) {
        console.warn("[ConversationTabView] ignored stale model failure", {
          agentType: selectedAgent,
          connectionId: conn.connectionId,
          model: target,
          currentTarget: requestedModelRef.current,
          error,
        })
        return
      }
      setFailedModel(target)
      clearRequestedModel(target)
      setModelReapplyAttempt((current) =>
        current?.target === target ? null : current
      )
      console.error("[ConversationTabView] selected model was not confirmed", {
        agentType: selectedAgent,
        connectionId: conn.connectionId,
        model: target,
        error,
      })
      toast.error(tConfig("modelPicker.modelFailed"))
      if (selection.actual) {
        const actual = selection.actual
        void persistConfirmedModel(actual).catch((persistError) => {
          console.error("[ConversationTabView] persist actual model failed", {
            model: actual,
            error: persistError,
          })
        })
      }
    },
    [
      clearRequestedModel,
      conn.connectionId,
      persistConfirmedModel,
      selectedAgent,
      tConfig,
    ]
  )
  useEffect(() => {
    setFailedModel(null)
  }, [conn.connectionId])
  useEffect(() => {
    const live = conn.configOptions?.find(isModelConfigOption)
    setFailedModel((current) =>
      live?.kind.current_value === current ? null : current
    )
  }, [conn.configOptions])

  useEffect(() => {
    if (!connectionReady || connStatus === "prompting") return
    // 预热完成后才读到默认值，且连接无法切换或确认时，让队首显示失败并允许重试。
    if (
      draftDefault &&
      !manualModelSelectionRef.current &&
      draftConfigValues.model === draftDefault &&
      conn.modelSwitchCapability !== "interactive" &&
      liveModelOption?.kind.current_value !== draftDefault
    ) {
      if (failedModel !== draftDefault) handleModelSwitchFailure(draftDefault)
      return
    }
    const seededTarget = sessionModelSeedTargetRef.current
    if (seededTarget && draftConfigValues.model !== seededTarget) return
    sessionModelSeedTargetRef.current = null
    // 当前会话只提供已确认的值。新上线的模型直接由宿主按最新目录核验。
    const liveOptions = (conn.configOptions ?? []).map((option) =>
      gatewayModelSwitch && fixedModelOption && isModelConfigOption(option)
        ? {
            ...option,
            kind: { ...option.kind, options: fixedModelOption.kind.options },
          }
        : option
    )
    const commands = planSessionConfigSync(
      connectionConfigOptions.filter(
        (option) => !isContextBudgetConfigId(option.id)
      ),
      liveOptions,
      draftConfigValues
    )
    for (const { configId, valueId } of commands) {
      const live = conn.configOptions?.find((option) => option.id === configId)
      const isModel =
        configId === "model" || (live && isModelConfigOption(live))
      if (contextWindowPending && (!isModel || restartForModel)) continue
      if (isModel && failedModel === valueId) continue
      const sourceConnectionId = conn.connectionId
      const pendingKey = JSON.stringify([sourceConnectionId, configId, valueId])
      if (configSyncPendingRef.current.has(pendingKey)) continue
      configSyncPendingRef.current.add(pendingKey)
      const isCurrent = () => {
        const current = modelSelectionRef.current
        return (
          current.connectionId === sourceConnectionId &&
          current.agentType === selectedAgent &&
          (!isModel || current.target === valueId)
        )
      }
      void handleSetConfigOption(configId, valueId)
        .then(() => {
          if (!isModel || !isCurrent()) return
          clearRequestedModel(valueId)
          setFailedModel(null)
          setModelReapplyAttempt((current) =>
            current?.target === valueId ? null : current
          )
          void persistConfirmedModel(valueId).catch((error: unknown) => {
            console.error(
              "[ConversationTabView] persist confirmed model failed",
              {
                connectionId: sourceConnectionId,
                model: valueId,
                error,
              }
            )
          })
        })
        .catch((error: unknown) => {
          if (!isCurrent()) return
          if (isModel) {
            handleModelSwitchFailure(valueId, error)
            return
          }
          if (!live || live.kind.type !== "select") return
          setDraftConfigValues((current) => {
            if (current[configId] !== valueId) return current
            const next = { ...current, [configId]: live.kind.current_value }
            saveConfigPreference(
              selectedAgent,
              configId,
              live.kind.current_value
            )
            return next
          })
          console.error("[ConversationTabView] config option rejected", {
            configId,
            valueId,
            error,
          })
        })
        .finally(() => configSyncPendingRef.current.delete(pendingKey))
    }
  }, [
    conn.configOptions,
    conn.connectionId,
    conn.modelSwitchCapability,
    connStatus,
    connectionConfigOptions,
    connectionReady,
    clearRequestedModel,
    contextWindowPending,
    restartForModel,
    gatewayModelSwitch,
    fixedModelOption,
    liveModelOption,
    draftDefault,
    draftConfigValues,
    fixedOptions,
    failedModel,
    handleModelSwitchFailure,
    handleSetConfigOption,
    persistConfirmedModel,
    selectedAgent,
  ])

  // A freshly published model may be present in Fusion and the fixed selector
  // before the running ACP process has re-read its native model projection.
  // When the session is idle, reconnect once with the same session id so the
  // Agent advertises the updated model list. Never interrupt a live turn or a
  // connection owned by another client.
  useEffect(() => {
    if (
      !hasManagedGatewayModelProjection(selectedAgent) ||
      conn.modelSwitchCapability !== "interactive"
    ) {
      return
    }
    const target = requestedModel
    const live = conn.configOptions?.find(isModelConfigOption)
    const fixed = fixedOptions.config_options.find(isModelConfigOption)
    const targetIsKnown = Boolean(
      target &&
      fixed?.kind.type === "select" &&
      fixed.kind.options.some((option) => option.value === target)
    )
    if (
      target &&
      targetIsKnown &&
      live?.kind.type === "select" &&
      !live.kind.options.some((option) => option.value === target) &&
      (conn.isViewer || conn.isDelegationChild)
    ) {
      handleModelSwitchFailure(target)
      return
    }
    if (
      !target ||
      !fixed ||
      fixed.kind.type !== "select" ||
      !fixed.kind.options.some((option) => option.value === target) ||
      !connectionReady ||
      !conn.selectorsReady ||
      conn.isViewer ||
      conn.isDelegationChild ||
      !conn.connectionId
    ) {
      return
    }
    if (connStatus === "prompting") return
    if (!live || live.kind.type !== "select") return
    if (live.kind.current_value === target) {
      clearRequestedModel(target)
      if (modelReapplyAttempt?.target === target) {
        setModelReapplyAttempt(null)
      }
      return
    }
    if (
      !restartForModel &&
      (gatewayModelSwitch ||
        live.kind.options.some((option) => option.value === target))
    )
      return
    if (modelReapplyAttempt || conn.replacementPending) return

    const sourceConnectionId = conn.connectionId
    setModelReapplyAttempt({
      target,
      sourceConnectionId,
      replacementConnectionId: null,
      startedAt: Date.now(),
    })
    void acpActions
      .reapplyConfig(tabId, true, dbConvIdRef.current ?? undefined, {
        ...draftConfigValues,
        model: target,
      })
      .catch((error: unknown) => {
        handleModelSwitchFailure(target, error)
      })
  }, [
    acpActions,
    conn.configOptions,
    conn.connectionId,
    conn.isDelegationChild,
    conn.isViewer,
    conn.modelSwitchCapability,
    conn.selectorsReady,
    connStatus,
    connectionConfigOptions,
    connectionReady,
    clearRequestedModel,
    fixedOptions.config_options,
    handleModelSwitchFailure,
    selectedAgent,
    modelReapplyAttempt,
    requestedModel,
    restartForModel,
    gatewayModelSwitch,
    conn.replacementPending,
    draftConfigValues,
    tabId,
  ])

  useEffect(() => {
    if (
      !modelReapplyAttempt ||
      modelReapplyAttempt.replacementConnectionId ||
      !conn.connectionId ||
      conn.connectionId === modelReapplyAttempt.sourceConnectionId
    ) {
      return
    }
    setModelReapplyAttempt((current) =>
      current &&
      current.sourceConnectionId === modelReapplyAttempt.sourceConnectionId
        ? { ...current, replacementConnectionId: conn.connectionId }
        : current
    )
  }, [conn.connectionId, modelReapplyAttempt])

  const modelReapplyTarget = modelReapplyAttempt?.target
  useEffect(() => {
    if (!modelReapplyAttempt || !modelReapplyTarget) {
      return
    }
    const target = modelReapplyTarget
    const remaining = Math.max(
      0,
      modelReapplyTimeoutMs(selectedAgent) -
        (Date.now() - modelReapplyAttempt.startedAt)
    )
    const timer = setTimeout(() => {
      handleModelSwitchFailure(target)
    }, remaining)
    return () => clearTimeout(timer)
  }, [
    handleModelSwitchFailure,
    modelReapplyAttempt,
    modelReapplyTarget,
    selectedAgent,
  ])

  // 重连后只接受 Agent 明确确认的目标模型。
  useEffect(() => {
    if (
      !modelReapplyAttempt ||
      !modelReapplyAttempt.replacementConnectionId ||
      conn.connectionId !== modelReapplyAttempt.replacementConnectionId ||
      !conn.selectorsReady
    ) {
      return
    }
    const live = conn.configOptions?.find(isModelConfigOption)
    if (!live || live.kind.type !== "select") {
      handleModelSwitchFailure(modelReapplyAttempt.target)
      return
    }
    if (live.kind.current_value === modelReapplyAttempt.target) {
      setModelReapplyAttempt(null)
      clearRequestedModel(modelReapplyAttempt.target)
      setFailedModel(null)
      void persistConfirmedModel(modelReapplyAttempt.target).catch((error) => {
        console.error("[ConversationTabView] persist reapplied model failed", {
          model: modelReapplyAttempt.target,
          error,
        })
      })
      return
    }
    if (
      !live.kind.options.some(
        (option) => option.value === modelReapplyAttempt.target
      )
    ) {
      handleModelSwitchFailure(modelReapplyAttempt.target)
    }
  }, [
    conn.configOptions,
    conn.connectionId,
    conn.selectorsReady,
    clearRequestedModel,
    handleModelSwitchFailure,
    modelReapplyAttempt,
    persistConfirmedModel,
    selectedAgent,
  ])
  const draftModelUnavailable =
    draftChoices !== null &&
    (!draftChoices.length ||
      Boolean(
        draftConfigValues.model &&
        !draftChoices.some((option) => option.value === draftConfigValues.model)
      ))
  const ensureSelectedModelReady = useCallback(() => {
    if (contextWindowPending || conn.replacementPending || modelReapplyAttempt)
      return false
    // 重连初期的配置可能来自其他会话的缓存，不能据此确认本次选择。
    if (requestedModel && !conn.selectorsReady) return false
    const target = draftConfigValues.model
    if (
      dbConversationId == null &&
      hasManagedGatewayModelProjection(selectedAgent) &&
      (!canReconcileModelConfig ||
        draftModelUnavailable ||
        !conn.selectorsReady ||
        (draftDefault &&
          !manualModelSelectionRef.current &&
          target !== draftDefault) ||
        (!target && conn.modelSwitchCapability === "interactive"))
    )
      return false
    if (!target) return true
    const live = conn.configOptions?.find(isModelConfigOption)
    // 历史会话的固定模型可能没有可切换的 ACP 选项。
    if (
      !live &&
      dbConversationId != null &&
      conn.modelSwitchCapability === "none" &&
      !requestedModel &&
      !modelReapplyAttempt &&
      !failedModel
    )
      return true
    const unconfirmed =
      (connectionReady || conn.selectorsReady || failedModel === target) &&
      live?.kind.current_value !== target
    // 已确认的存活会话不受新目录可用性变化拦截，由请求后端返回实际结果。
    return !unconfirmed
  }, [
    canReconcileModelConfig,
    conn.configOptions,
    conn.modelSwitchCapability,
    conn.selectorsReady,
    conn.replacementPending,
    connectionReady,
    contextWindowPending,
    dbConversationId,
    draftConfigValues.model,
    draftDefault,
    draftModelUnavailable,
    failedModel,
    modelReapplyAttempt,
    requestedModel,
    selectedAgent,
  ])
  const selectedModelReady =
    ensureSelectedModelReady() &&
    (!stagedHead ||
      Boolean(
        pendingDraftKey && conn.selectorsReady && conn.sessionId === externalId
      ))
  const selectedModelReadyRef = useRef(selectedModelReady)
  useEffect(() => {
    selectedModelReadyRef.current = selectedModelReady
  }, [selectedModelReady])
  const modelSelectionFailed = Boolean(
    failedModel &&
    failedModel === draftConfigValues.model &&
    !selectedModelReady
  )
  const waitingItemId =
    isActive &&
    isDocumentVisible &&
    accountStatus === "authenticated" &&
    !requestsBlocked &&
    !outboxFlushPending &&
    !msgQueueHeadBlocked &&
    !modelSelectionFailed &&
    !contextFailed &&
    mqEditingItemId == null &&
    connStatus !== "prompting" &&
    (!promptConnectionReady || !selectedModelReady)
      ? msgQueueHeadId
      : undefined
  const needsAgentList = !hasPersistedConversation && !canStartDraft
  const needsModelList =
    hasManagedGatewayModelProjection(selectedAgent) &&
    (!canReconcileModelConfig || draftModelUnavailable)
  const canRecoverConnection =
    canAutoConnect &&
    !conn.loadError &&
    (!hasPersistedConversation || !!externalId)
  const queuedConnectionId =
    canRecoverConnection &&
    (selectedAgent === "codex" || selectedAgent === "claude_code") &&
    conn.agentType === selectedAgent &&
    conn.connectedWorkingDir === workingDirForConnection &&
    (connStatus === "connecting" ||
      (connStatus === "connected" && !conn.replacementPending))
      ? conn.connectionId
      : null
  function queueSetupStage(): QueueActivity["stage"] {
    if (needsAgentList && agentsLoaded) return "agentUnavailable"
    if (draftModelUnavailable) return "modelUnavailable"
    if (connStatus === "error" || autoConnectError || detailError)
      return "connectionFailed"
    if (!workingDirForConnection || !canAutoConnect) return "preparing"
    if (contextWindowPending || conn.replacementPending)
      return "applyingSettings"
    if (!promptConnectionReady || (stagedHead && connSessionId !== externalId))
      return "connecting"
    return "confirmingModel"
  }
  const { activity: queueActivity, reset: resetQueueWait } = useQueueSetup({
    itemId: waitingItemId,
    conversationId: dbConversationId,
    snapshotId: queuedConnectionId,
    stage: queueSetupStage(),
    recover(immediate) {
      if (acpLoadError || !waitingItemId || !mqContains(waitingItemId)) return
      if (needsAgentList) {
        // 首次加载已有共享请求，避免每次提前提交都再扫描一次。
        if (immediate && !agentsLoaded) return
        return refreshAgents()
      }
      if (needsModelList) handleModelListOpen()
      if (queuedConnectionId) return reconnect()
      // 提交时已经触发连接，后续复查避免重启正在替换的连接。
      if (immediate || !canRecoverConnection || conn.replacementPending) return
      return ensureConnected()
    },
  })
  const queueForDisplay = useMemo(() => {
    if (!modelSelectionFailed || !msgQueue.length || msgQueue[0].blocked)
      return msgQueue
    return [{ ...msgQueue[0], blocked: true }, ...msgQueue.slice(1)]
  }, [modelSelectionFailed, msgQueue])
  useEffect(() => {
    if (!contextFailed || msgQueueLength === 0 || msgQueueHeadBlocked) return
    const next = mqDequeue()
    if (next) mqRequeueItemFront({ ...next, blocked: true })
  }, [
    contextFailed,
    msgQueueLength,
    msgQueueHeadBlocked,
    mqDequeue,
    mqRequeueItemFront,
  ])
  const selectedModeId = useMemo(() => {
    if (connectionModes.length === 0) return null
    if (modeId && connectionModes.some((mode) => mode.id === modeId)) {
      return modeId
    }
    const liveModeId = conn.modes?.current_mode_id
    if (liveModeId && connectionModes.some((mode) => mode.id === liveModeId)) {
      return liveModeId
    }
    return connectionModes[0]?.id ?? null
  }, [conn.modes?.current_mode_id, connectionModes, modeId])

  const handleModeError = useCallback(
    (error: unknown, previousModeId: string | null) => {
      const fallbackModeId =
        previousModeId &&
        connectionModes.some((mode) => mode.id === previousModeId)
          ? previousModeId
          : (connectionModes[0]?.id ?? null)
      if (!fallbackModeId || !fixedOptions.modes) return
      setModeId(fallbackModeId)
      saveModePreference(selectedAgent, {
        ...fixedOptions.modes,
        current_mode_id: fallbackModeId,
      })
      const fallback = connectionModes.find(
        (mode) => mode.id === fallbackModeId
      )
      const errorMessage =
        error instanceof Error ? error.message : String(error)
      console.error("[ConversationTabView] mode rejected", {
        agentType: selectedAgent,
        requestedModeId: selectedModeId,
        fallbackModeId,
        error: errorMessage,
      })
      toast.error(
        tConfig("modeChangeFailed", { mode: fallback?.name ?? fallbackModeId })
      )
    },
    [
      connectionModes,
      fixedOptions.modes,
      selectedAgent,
      selectedModeId,
      tConfig,
    ]
  )

  useEffect(() => {
    if (connSessionId) {
      sessionIdRef.current = connSessionId
    }
  }, [connSessionId])

  // Mirror the connection's load failure (set on `session_load_failed` from
  // the agent) onto the per-conversation runtime session so the detail UI
  // can surface it next to detail-load errors. Cleared automatically when
  // the connection's loadError clears (e.g. via Reload).
  const connLoadError = conn.loadError
  useEffect(() => {
    setAcpLoadError(effectiveConversationId, connLoadError ?? null)
  }, [connLoadError, effectiveConversationId, setAcpLoadError])

  // Promote the completed turn on the prompting→idle edge. (There is no longer
  // an ordering constraint against a setLiveMessage cleanup: the liveMessage
  // sink writes the runtime store from the connection dispatch, not a React
  // effect — see registerLiveMessageSink.)
  const prevConnStatusRef = useRef(connStatus)
  useEffect(() => {
    const wasPrompting = prevConnStatusRef.current === "prompting"
    prevConnStatusRef.current = connStatus
    if (!wasPrompting || connStatus === "prompting") return

    // Turn completed — promote liveMessage + optimisticTurns to localTurns.
    // Don't pass conn.liveMessage: this panel no longer subscribes to it (the
    // connection snapshot is stable across streaming tokens — see useConnection),
    // so reading it here would be stale. COMPLETE_TURN falls back to
    // session.liveMessage, which the connection dispatch's sink wrote
    // synchronously as the final chunk landed (turn_complete flushes the stream
    // queue BEFORE the status change), so it already holds the final message.
    const runtime = getRuntimeSession(effectiveConversationId)
    if (
      runtime &&
      (runtime.liveMessage ||
        runtime.optimisticTurns.length ||
        runtime.syncState !== "idle")
    )
      completeTurn(effectiveConversationId)

    // Cancel previous metadata sync (handles rapid consecutive turns)
    syncCancelRef.current?.()
    syncCancelRef.current = null

    const persistedId = dbConvIdRef.current
    if (persistedId && persistedId > 0) {
      syncCancelRef.current = syncTurnMetadata(
        persistedId,
        effectiveConversationId
      )
    }
  }, [completeTurn, connStatus, effectiveConversationId, syncTurnMetadata])

  // Auto-send queued messages when agent finishes responding.
  // Refs are synced via useEffect; the auto-send effect is declared
  // AFTER completeTurn so React runs it second.
  const autoSendQueueRef = useRef<() => QueuedMessage | undefined>(mqDequeue)
  useEffect(() => {
    autoSendQueueRef.current = mqDequeue
  }, [mqDequeue])
  const handleSendRef = useRef<
    (
      draft: PromptDraft,
      modeId?: string | null,
      opts?: {
        fromQueueFlush?: boolean
        queuedMessage?: QueuedMessage
        scenarioPrepared?: boolean
      }
    ) => boolean | void | Promise<boolean>
  >(() => {})
  // Timestamp of the last send that bounced with TurnBusyError. The flush below
  // backs off after a bounce so repeated busy rejections (backend still running
  // another turn while this client believes it is idle) don't spin one failed
  // send per round-trip.
  const lastFlushBounceAtRef = useRef(0)

  // Flush queued messages whenever the agent is idle. This is the queue's send
  // engine, covering BOTH:
  //   - the normal case: a message queued while the agent was prompting, sent
  //     once the turn completes (prompting→connected drives syncState→idle); and
  //   - a draft re-queued by a bounced concurrent send that landed AFTER the
  //     prompting→connected transition already passed — which an edge-triggered
  //     flush would strand until the next turn.
  // Gated on syncState !== "awaiting_persist" so exactly one item flushes at a
  // time: dequeuing + sending appends an optimistic turn → awaiting_persist,
  // which blocks re-entry until that send settles (the turn completes, or it
  // bounces and rolls back to idle to retry the next item). A bounce backoff
  // rate-limits retries against a still-busy backend.
  const sendQueuedMessage = useCallback(
    (item: QueuedMessage) => {
      const restoreRejectedItem = (accepted: boolean | void) => {
        if (accepted !== false || mqContains(item.id)) return
        mqRequeueItemFront({ ...item, blocked: true })
      }
      try {
        const result = handleSendRef.current(item.draft, item.modeId, {
          fromQueueFlush: true,
          queuedMessage: item,
        })
        if (result instanceof Promise) {
          void result.then(restoreRejectedItem).catch((error: unknown) => {
            console.error("[ConversationTabView] queued message failed", {
              messageId: item.id,
              error,
            })
            restoreRejectedItem(false)
          })
        } else {
          restoreRejectedItem(result)
        }
      } catch (error) {
        console.error("[ConversationTabView] queued message failed", {
          messageId: item.id,
          error,
        })
        restoreRejectedItem(false)
      }
    },
    [mqContains, mqRequeueItemFront]
  )

  const reconnectQueue = useCallback(() => {
    void reconnect().catch((error: unknown) => {
      toast.error(toErrorMessage(error))
    })
  }, [reconnect])

  const retryQueueSetup = useCallback(() => {
    if (requestsBlocked || accountStatus !== "authenticated") return true
    if (connStatus === "prompting") return false
    if (retryChatDirectory()) return true
    if (needsAgentList) {
      void refreshAgents()
      return true
    }
    if (needsModelList) handleModelListOpen()
    if (!canRecoverConnection) {
      if (dbConvIdRef.current && !detailLoading && !acpLoadError) {
        refetchDetail(effectiveConversationId, { preserveLive: true })
      }
      return true
    }
    if (conn.replacementPending) {
      void acpActions
        .reapplyConfig(
          tabId,
          true,
          dbConvIdRef.current ?? undefined,
          draftConfigValues
        )
        .catch((error: unknown) => toast.error(toErrorMessage(error)))
      return true
    }
    retryContextWindow()
    if (promptConnectionReady && selectedModelReady) return false
    reconnectQueue()
    return true
  }, [
    accountStatus,
    acpActions,
    acpLoadError,
    canRecoverConnection,
    conn.replacementPending,
    connStatus,
    detailLoading,
    draftConfigValues,
    effectiveConversationId,
    handleModelListOpen,
    needsAgentList,
    needsModelList,
    promptConnectionReady,
    reconnectQueue,
    refetchDetail,
    refreshAgents,
    requestsBlocked,
    retryChatDirectory,
    retryContextWindow,
    selectedModelReady,
    tabId,
  ])

  const handleSendAgentInputNow = useCallback(
    (id: string) => {
      const conversationId = dbConvIdRef.current
      if (!conn.connectionId || conversationId == null || conn.isViewer) return
      void reviseAgentInput(conn.connectionId, conversationId, id, {
        action: "send_now",
      }).catch((error) => {
        console.error("[agent-input] send now failed", {
          messageId: id,
          error,
        })
        toast.error(tAgentInput("sendNowFailed"))
      })
    },
    [conn.connectionId, conn.isViewer, tAgentInput]
  )

  const handleQueueSendNow = useCallback(
    (id: string) => {
      if (!mqMoveToFront(id)) return
      if (retryQueueSetup()) return
      if (
        connStatus !== "prompting" ||
        conn.isViewer ||
        !dbConvIdRef.current ||
        !selectedModelReady
      )
        return
      const item = mqDequeue()
      if (!item) return
      if (item.delivery === "agent_input" || item.draft.skillPackage) {
        mqRequeueItemFront(item)
        return
      }
      const conversationId = dbConvIdRef.current
      if (conversationId == null) {
        mqRequeueItemFront(item)
        return
      }
      pendingInputAckIdsRef.current.add(item.id)
      void queueAgentInput(conversationId, item.id, {
        blocks: item.draft.blocks,
        display_text: item.draft.displayText,
        mode_id: item.modeId,
        delivery: "interrupt",
      })
        .then((accepted) => {
          if (!settledInputBeforeAckRef.current.delete(item.id)) {
            recordLocalAcceptedInputs([accepted])
          }
        })
        .catch((error) => {
          if (settledInputBeforeAckRef.current.delete(item.id)) return
          mqRequeueItemFront({
            ...item,
            delivery: "agent_input",
            inputDelivery: "interrupt",
            blocked: true,
          })
          console.error("[agent-input] immediate submission failed", {
            messageId: id,
            error,
          })
          toast.error(tAgentInput("durableQueueFailed"))
        })
        .finally(() => {
          pendingInputAckIdsRef.current.delete(item.id)
          settledInputBeforeAckRef.current.delete(item.id)
        })
    },
    [
      connStatus,
      conn.isViewer,
      selectedModelReady,
      recordLocalAcceptedInputs,
      pendingInputAckIdsRef,
      settledInputBeforeAckRef,
      mqDequeue,
      mqRequeueItemFront,
      mqMoveToFront,
      retryQueueSetup,
      tAgentInput,
    ]
  )

  useEffect(() => {
    if (
      accountStatus !== "authenticated" ||
      requestsBlocked ||
      !promptConnectionReady ||
      !selectedModelReady ||
      mqEditingItemId != null
    )
      return
    if (forkPending) return
    if (runtimeSyncState === "awaiting_persist") return
    if (outboxFlushPending) return
    if (!msgQueueHeadId) return
    if (msgQueueHeadBlocked) return
    // 本次提交已同步完成上一轮并更新发送回调后，立即取队首。只有被退回的消息需要退避。
    let cancelled = false
    const flush = () => {
      const current = connectionStore.getConnection(tabId)
      const requested = requestedModelRef.current
      const currentModel = current?.configOptions?.find(isModelConfigOption)
      if (
        cancelled ||
        current?.connectionId !== conn.connectionId ||
        current?.status !== "connected" ||
        current.sessionId !== connSessionId ||
        connectionStore.isReplacing(tabId) ||
        (requested && currentModel?.kind.current_value !== requested) ||
        getRuntimeSession(effectiveConversationId)?.syncState ===
          "awaiting_persist" ||
        !promptConnectionReadyRef.current ||
        !selectedModelReadyRef.current ||
        forkPendingRef.current ||
        !mqContains(msgQueueHeadId)
      )
        return
      const next = autoSendQueueRef.current()
      if (!next) return
      if (next.blocked || next.id !== msgQueueHeadId) mqRequeueItemFront(next)
      else sendQueuedMessage(next)
    }
    const wait = flushRetryDelayMs(Date.now(), lastFlushBounceAtRef.current)
    if (wait > 0) {
      const timer = setTimeout(flush, wait)
      return () => clearTimeout(timer)
    }
    queueMicrotask(flush)
    return () => {
      cancelled = true
    }
  }, [
    accountStatus,
    conn.connectionId,
    connSessionId,
    connectionStore,
    effectiveConversationId,
    tabId,
    requestsBlocked,
    promptConnectionReady,
    selectedModelReady,
    forkPending,
    forkPendingRef,
    runtimeSyncState,
    mqContains,
    msgQueueHeadId,
    msgQueueHeadBlocked,
    mqEditingItemId,
    mqRequeueItemFront,
    outboxFlushPending,
    sendQueuedMessage,
  ])

  // Mirror the connection's liveMessage into the runtime session OUTSIDE React.
  // The connection dispatch invokes this sink synchronously whenever liveMessage
  // changes (streaming deltas, tool updates, the prompt-start reset), so the
  // streaming content flows straight to the runtime store — which the message
  // list renders — WITHOUT this keep-alive panel re-rendering per token (the old
  // mirror effect required a per-token render just to run). The sink writes
  // non-null values with isLive = (status === "prompting"), which tells the
  // runtime reducer to bypass its stale-reconnect-replay guard (matters for the
  // rekey path: close+reopen mid-turn, where detail.turns may already hold user
  // turns that would otherwise drop the live assistant stream). Turn-end clearing
  // is owned by COMPLETE_TURN (nulls liveMessage); unmount clearing by
  // removeConversation. `tabId` is the connection contextKey.
  useEffect(() => {
    return acpActions.registerLiveMessageSink(
      tabId,
      effectiveConversationId,
      (liveMessage, isLive) =>
        setLiveMessage(effectiveConversationId, liveMessage, isLive)
    )
  }, [acpActions, tabId, effectiveConversationId, setLiveMessage])

  // 快照补齐挂载前的消息。实时事件逐条处理，避免同一批次的多条消息或短回合被漏掉。
  const receiveUserMessage = useCallback(
    (messageId: string, blocks: UserMessageBlock[]) => {
      forgetAcceptedAgentInput(messageId)
      appendViewerUserTurn(
        effectiveConversationId,
        buildUserTurnFromMessageBlocks(messageId, blocks)
      )
    },
    [appendViewerUserTurn, effectiveConversationId, forgetAcceptedAgentInput]
  )
  useEffect(() => {
    const pending = conn.pendingUserMessage
    if (pending) receiveUserMessage(pending.messageId, pending.blocks)
  }, [conn.pendingUserMessage, receiveUserMessage])

  useAcpEvent(
    useCallback(
      (envelope: EventEnvelope) => {
        if (
          envelope.type !== "user_message" &&
          envelope.type !== "agent_input_changed"
        )
          return
        // 同一批事件可能先于 React 渲染，读取本次事件处理后的连接状态。
        const current = connectionStore.getConnection(tabId)
        if (!current || envelope.connection_id !== current.connectionId) return
        if (envelope.type === "user_message") {
          acknowledgeQueuedInput(envelope.message_id)
          receiveUserMessage(envelope.message_id, envelope.blocks)
          return
        }
        const item = envelope.item
        acknowledgeQueuedInput(item.id)
        if (
          item.status === "deleted" ||
          item.status === "consumed" ||
          isCurrentPromptReceipt(item, current.pendingUserMessage)
        ) {
          forgetAcceptedAgentInput(item.id)
        } else {
          syncLocalAcceptedInput(item)
        }
      },
      [
        acknowledgeQueuedInput,
        connectionStore,
        tabId,
        forgetAcceptedAgentInput,
        receiveUserMessage,
        syncLocalAcceptedInput,
      ]
    )
  )

  useEffect(() => {
    if (effectiveConversationId <= 0) return
    setExternalId(effectiveConversationId, detail?.summary.external_id ?? null)
  }, [effectiveConversationId, detail?.summary.external_id, setExternalId])

  useEffect(() => {
    if (!connSessionId) return
    setExternalId(effectiveConversationId, connSessionId)
  }, [connSessionId, effectiveConversationId, setExternalId])

  useEffect(() => {
    if (dbConversationId == null) return
    if (reloadSignal === latestReloadSignal.current) return
    latestReloadSignal.current = reloadSignal
    pendingReloadState.current = {
      signal: reloadSignal,
      sawLoading: false,
    }
    refetchDetail(effectiveConversationId)
  }, [dbConversationId, effectiveConversationId, reloadSignal, refetchDetail])

  useEffect(() => {
    const pending = pendingReloadState.current
    if (!pending) return

    if (detailLoading) {
      pending.sawLoading = true
      return
    }

    if (!pending.sawLoading) return

    pendingReloadState.current = null

    if (detailError) {
      toast.error(t("reloadFailed", { message: detailError }))
      return
    }

    toast.success(t("reloaded"))
  }, [detailLoading, detailError, t])

  // Cleanup runtime data on unmount (tab close)
  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
      syncCancelRef.current?.()
      if (connStatusRef.current === "prompting" && !isViewerRef.current) {
        // Owner, agent still responding — keep the session for deferred cleanup
        // (the background turn_complete handler removes it once done).
        setPendingCleanup(effectiveConversationId, true)
      } else {
        // Idle owner, or a VIEWER (any status): remove immediately. A viewer's
        // unmount detaches its attach subscription, so no turn_complete will
        // arrive to resolve a deferred cleanup — deferring would leak the
        // runtime session (especially in web mode, which has no event firehose
        // after detach).
        removeConversation(effectiveConversationId)
      }
    }
  }, [effectiveConversationId, removeConversation, setPendingCleanup])

  const enqueueAgentDraft = useCallback(
    async (
      draft: PromptDraft,
      modeId: string | null,
      requestedDelivery: InputDelivery
    ) => {
      const stopping = stoppingConnection.current?.id === conn.connectionId
      const delivery: InputDelivery = stopping ? "queue" : requestedDelivery
      const id = `agent-input-${randomUUID()}`
      const conversationId = dbConvIdRef.current
      if (conversationId == null) {
        mqEnqueueAgentInput(id, draft, modeId, delivery)
        return true
      }
      pendingInputAckIdsRef.current.add(id)
      try {
        const payload = {
          blocks: draft.blocks,
          display_text: draft.displayText,
          mode_id: modeId,
          delivery,
        }
        // 停止超时会替换连接，按会话持久化可让新连接继续投递同一个消息 ID。
        const accepted =
          !stopping && conn.connectionId && connStatus === "prompting"
            ? await submitAgentInput(
                conn.connectionId,
                conversationId,
                id,
                payload
              )
            : await queueAgentInput(conversationId, id, payload)
        if (!settledInputBeforeAckRef.current.delete(id)) {
          recordLocalAcceptedInputs([accepted])
        }
      } catch (error) {
        if (settledInputBeforeAckRef.current.delete(id)) return true
        mqRequeueItemFront({
          id,
          draft,
          modeId,
          delivery: "agent_input",
          inputDelivery: delivery,
          queuedAt: Date.now(),
          blocked: true,
        })
        console.error("[agent-input] durable submission failed", {
          conversationId,
          messageId: id,
          error,
        })
        toast.error(tAgentInput("durableQueueFailed"))
      } finally {
        pendingInputAckIdsRef.current.delete(id)
        settledInputBeforeAckRef.current.delete(id)
      }
      return true
    },
    [
      conn.connectionId,
      connStatus,
      recordLocalAcceptedInputs,
      mqEnqueueAgentInput,
      mqRequeueItemFront,
      tAgentInput,
    ]
  )

  // 首次发送和邀请 Bot 共用同一套对话创建、目录绑定和运行时标识。
  const createAndBind = useCallback(
    async (title: string, preserveDraft = false) => {
      const snapshot =
        preserveDraft && !directChat
          ? captureConversationWindowDraft(tabId, draftStorageKey)
          : null
      const chat = ownTab?.isChat
        ? await createChatConversation(selectedAgent, title, ownTab.workingDir)
        : null
      const id =
        chat?.conversationId ??
        (await createConversation(folderId, selectedAgent, title))
      dbConvIdRef.current = id
      setExternalId(effectiveConversationId, sessionIdRef.current ?? null)
      setDbConversationId(effectiveConversationId, id)
      if (!mountedRef.current) {
        setPendingCleanup(effectiveConversationId, true)
        void refreshConversations()
        return null
      }
      if (chat) upsertFolder(chat.folder)
      if (preserveDraft) {
        const key = buildConversationDraftStorageKey(id)
        moveMessageInputDraft(draftStorageKey, key)
        if (snapshot?.doc)
          saveMessageInputDraftV2(key, stripEmbeddedReferences(snapshot.doc))
        if (snapshot) seedConversationWindowDraft(tabId, snapshot)
      }
      setCreatedConversationId(id)
      bindConversationTab(
        tabId,
        id,
        selectedAgent,
        title,
        effectiveConversationId,
        chat?.folderId,
        chat?.folder.path
      )
      if (!preserveDraft) clearMessageInputDraft(draftStorageKey)
      void refreshConversations()
      return { id, folderId: chat?.folderId ?? folderId }
    },
    [
      tabId,
      draftStorageKey,
      ownTab,
      directChat,
      selectedAgent,
      folderId,
      effectiveConversationId,
      setExternalId,
      setDbConversationId,
      setPendingCleanup,
      refreshConversations,
      upsertFolder,
      bindConversationTab,
    ]
  )

  const ensureBotConversation = async (name: string) => {
    if (dbConvIdRef.current) return dbConvIdRef.current
    if (
      createConversationPendingRef.current ||
      hasSentMessage ||
      (!ownTab?.isChat && folderId <= 0)
    ) {
      throw new Error(tBots("conversationBusy"))
    }
    createConversationPendingRef.current = true
    try {
      const saved = await createAndBind(
        directChat ? name : tBots("conversationTitle", { name }),
        true
      )
      if (!saved) throw new Error(tBots("inviteFailed"))
      await updateConversationStatus(saved.id, "pending_review")
      return saved.id
    } finally {
      createConversationPendingRef.current = false
    }
  }

  const handleSend = useCallback(
    (
      draft: PromptDraft,
      selectedModeIdArg?: string | null,
      // `fromQueueFlush` marks the auto-flush draining the queue head — that
      // path always sends and, on a bounce, re-queues at the FRONT. A direct
      // input send (no flag) must NOT jump ahead of already-queued items: when
      // a queue exists it tail-enqueues instead of sending, and on a bounce it
      // re-queues at the TAIL.
      opts?: {
        fromQueueFlush?: boolean
        queuedMessage?: QueuedMessage
        scenarioPrepared?: boolean
      }
    ) => {
      const fromQueueFlush = opts?.fromQueueFlush ?? false
      if (forkPendingRef.current) {
        if (fromQueueFlush && opts?.queuedMessage) {
          mqRequeueItemFront(opts.queuedMessage)
        }
        return false
      }
      // Defense in depth for restored queue items or callers bypassing the composer.
      if (parseSideQuestion(draft.displayText) !== null) {
        if (fromQueueFlush && opts?.queuedMessage) {
          mqRequeueItemFront({ ...opts.queuedMessage, blocked: true })
        }
        setSideOpen(true)
        return false
      }
      if (!fromQueueFlush && canResumeOffline) {
        if (!queueBeforeReady(draft, selectedModeIdArg ?? null)) return false
        reportSendEvent("offline", dbConvIdRef.current ?? undefined)
        // 已登记的连接由队首在本次提交后立即核对，避免发起两次重连。
        if (!queuedConnectionId) reconnectQueue()
        return true
      }
      if (!ensureSelectedModelReady()) {
        reportSendEvent("config_wait", dbConvIdRef.current ?? undefined)
        const modelFailed = modelSelectionFailed || draftModelUnavailable
        if (fromQueueFlush && opts?.queuedMessage) {
          mqRequeueItemFront(opts.queuedMessage)
        } else if (!modelFailed) {
          // 配置准备期间先接收草稿，确认完成后由现有 FIFO 队列自动发送。
          if (!queueBeforeReady(draft, selectedModeIdArg ?? null)) return false
          void ensureConnected().catch((error) => {
            console.error(
              "[ConversationTabView] connect while config pending",
              { error }
            )
          })
        } else {
          toast.error(tConfig("modelPicker.modelFailed"))
        }
        console.info("[ConversationTabView] send waiting for configuration", {
          connectionId: conn.connectionId,
          contextWindowPending,
          modelFailed,
          fromQueueFlush,
        })
        return !modelFailed
      }
      const packageRef = draft.skillPackage
      if (packageRef && !opts?.scenarioPrepared) {
        const prepareAndContinue = async (): Promise<boolean> => {
          const toastId = packageRef.hiddenFromDisplay
            ? undefined
            : toast.loading(
                `正在准备技能包 ${packageRef.slug}@${packageRef.version}`
              )
          try {
            await prepareScenarioPackage(
              packageRef,
              selectedAgent,
              workingDirForConnection
            )
            if (toastId !== undefined) {
              toast.success(`技能包 ${packageRef.slug} 已就绪`, {
                id: toastId,
              })
            }
            const continued = handleSendRef.current(
              { ...draft, skillPackage: undefined },
              selectedModeIdArg,
              { ...opts, scenarioPrepared: true }
            )
            return continued instanceof Promise
              ? continued
              : continued !== false
          } catch (error) {
            toast.error("技能包准备失败", {
              id: toastId,
              description: scenarioPackageErrorMessage(
                error,
                selectedAgent,
                (agentType) =>
                  tWelcome("agentNotReady", {
                    agent: getAgentDisplayName(agentType),
                    path: tWelcome("agentsSettingsPath"),
                  })
              ),
            })
            return false
          }
        }
        return prepareAndContinue()
      }
      if (
        shouldBlockUnboundSend(
          hasPersistedConversation,
          agentsLoaded,
          usableAgentCount
        )
      ) {
        toast.error(tWelcome("enableAgentFirstPlaceholder"))
        return false
      }
      if (shouldQueueBeforeConnection(promptConnectionReady, fromQueueFlush)) {
        const pending =
          dbConvIdRef.current != null
            ? enqueueAgentDraft(draft, selectedModeIdArg ?? null, "queue")
            : mqEnqueue(draft, selectedModeIdArg ?? null)
        showSubmittedMessage()
        void ensureConnected().catch((error) => {
          console.error("[ConversationTabView] restore before send:", error)
        })
        return pending
      }
      if (!promptConnectionReady) {
        if (fromQueueFlush && opts?.queuedMessage) {
          mqRequeueItemFront(opts.queuedMessage)
        }
        return
      }
      // Preserve FIFO: a direct send issued while the queue is non-empty joins
      // the tail rather than racing ahead of the queued items. Read the
      // queue length synchronously (it reflects a same-tick bounce requeue).
      const hostHasPending = visibleAgentInputs.some((item) =>
        ["waiting", "dispatching", "fallback_queued"].includes(item.status)
      )
      if (
        shouldQueueDirectSend(
          fromQueueFlush,
          mqGetQueueLength(),
          Number(hostHasPending || outboxFlushPending != null)
        )
      ) {
        if (
          !outboxFlushPending &&
          !mqGetQueueLength() &&
          dbConvIdRef.current != null
        )
          return enqueueAgentDraft(draft, selectedModeIdArg ?? null, "queue")
        return queueBeforeReady(draft, selectedModeIdArg ?? null)
      }

      const queuedMessage = opts?.queuedMessage
      if (fromQueueFlush && queuedMessage?.delivery === "agent_input") {
        const connectionId = conn.connectionId
        const conversationId = dbConvIdRef.current
        if (!connectionId || conversationId == null) {
          mqRequeueItemFront(queuedMessage)
          return
        }
        const staged = isQueuedInputDraft(queuedMessage.id)
        if (!staged)
          rememberSubmittedDraft(queuedMessage.draft, queuedMessage.modeId)
        pendingInputAckIdsRef.current.add(queuedMessage.id)
        return submitQueuedInput(connectionId, conversationId, queuedMessage)
          .then((accepted) => {
            if (staged) mqRemove(queuedMessage.id)
            if (
              accepted &&
              !settledInputBeforeAckRef.current.has(queuedMessage.id) &&
              accepted.status !== "consumed" &&
              accepted.status !== "deleted"
            ) {
              recordLocalAcceptedInputs([accepted])
            }
            return true
          })
          .catch((error) => {
            if (settledInputBeforeAckRef.current.has(queuedMessage.id)) {
              if (staged) mqRemove(queuedMessage.id)
              return true
            }
            console.error("[agent-input] queued submission failed", {
              messageId: queuedMessage.id,
              error,
            })
            toast.error(tAgentInput("durableQueueFailed"))
            return false
          })
          .finally(() => {
            pendingInputAckIdsRef.current.delete(queuedMessage.id)
            settledInputBeforeAckRef.current.delete(queuedMessage.id)
          })
      }

      // Single-flight the unbound new-tab create. A second direct submit fired
      // before the first create resolves (a double Enter / double click) would
      // otherwise append an optimistic turn it can never deliver: the
      // createConversationPendingRef guard further down returns AFTER the
      // optimistic append. Reject the duplicate here, before any optimistic
      // mutation. Only the unbound path (no persisted id yet) is single-flighted,
      // so persisted sends keep their concurrent queued-send behavior. Applies
      // equally to chat and normal new conversations.
      if (
        shouldRejectDuplicateCreate(
          dbConvIdRef.current != null,
          createConversationPendingRef.current
        )
      ) {
        if (fromQueueFlush && opts?.queuedMessage) {
          mqRequeueItemFront(opts.queuedMessage)
        }
        return false
      }

      const optimisticTurn = buildOptimisticUserTurnFromDraft(
        draft,
        sharedT("attachedResources"),
        queuedMessage ? `optimistic-${queuedMessage.id}` : undefined
      )
      if (selectedAgent === "claude_code")
        optimisticTurn.model = modelSelectionRef.current.actual
      const needsImageFallback =
        !conn.promptCapabilities.image &&
        draft.blocks.some((block) => block.type === "image")
      appendOptimisticTurn(
        effectiveConversationId,
        optimisticTurn,
        optimisticTurn.id
      )
      if (!fromQueueFlush) setSendSignal((prev) => prev + 1)
      setSyncState(effectiveConversationId, "awaiting_persist")
      setHasSentMessage(true)

      // Backend rejected the send because a turn was already in flight (another
      // co-controlling client, or a "prompting" status this client hadn't
      // observed yet). Roll back the optimistic user turn and drop the draft
      // into the queue above the input box — it auto-sends when the current
      // turn completes, identical to enqueuing while already prompting. Stamp
      // the bounce so the flush backs off instead of immediately retrying.
      let turnBounced = false
      let transientConnectionBounced = false
      let modeRejected = false
      const onTurnInProgress = () => {
        turnBounced = true
        lastFlushBounceAtRef.current = Date.now()
        removeOptimisticTurn(effectiveConversationId, optimisticTurn.id)
        if (dbConvIdRef.current != null && !fromQueueFlush) {
          void enqueueAgentDraft(
            draft,
            selectedModeIdArg ?? null,
            conn.isViewer ? "queue" : queueBehavior
          )
        } else if (queuedMessage) {
          mqRequeueItemFront(queuedMessage)
        } else {
          mqEnqueue(draft, selectedModeIdArg ?? null)
        }
      }
      const onImageAnalysisError = (error: unknown) => {
        const message = error instanceof Error ? error.message : String(error)
        toast.error(t("imageAnalysisFailed", { message }))
      }
      const onImageAnalysisRejected = (accepted: boolean) => {
        if (accepted || turnBounced || transientConnectionBounced) return true
        removeOptimisticTurn(effectiveConversationId, optimisticTurn.id)
        setSyncState(effectiveConversationId, "idle")
        if (fromQueueFlush && queuedMessage) {
          mqRequeueItemFront({ ...queuedMessage, blocked: true })
        } else {
          mqEnqueue(draft, selectedModeIdArg ?? null, { blocked: true })
        }
        return false
      }
      const onModeRejected = (
        error: unknown,
        previousModeId: string | null
      ) => {
        modeRejected = true
        removeOptimisticTurn(effectiveConversationId, optimisticTurn.id)
        setSyncState(effectiveConversationId, "idle")
        handleModeError(error, previousModeId)
      }
      const onSendError = (error: unknown) => {
        if (modeRejected) return
        removeOptimisticTurn(effectiveConversationId, optimisticTurn.id)
        setSyncState(effectiveConversationId, "idle")
        if (!isTransientConnectionSendError(error)) {
          if (needsImageFallback) {
            onImageAnalysisError(error)
          } else if (fromQueueFlush && queuedMessage) {
            mqRequeueItemFront({ ...queuedMessage, blocked: true })
          } else {
            mqEnqueue(draft, selectedModeIdArg ?? null, { blocked: true })
          }
          if (!needsImageFallback) {
            toast.error(toErrorMessage(error))
          }
          return
        }
        transientConnectionBounced = true
        lastFlushBounceAtRef.current = Date.now()
        if (fromQueueFlush && queuedMessage) {
          mqRequeueItemFront(queuedMessage)
        } else {
          mqEnqueue(draft, selectedModeIdArg ?? null)
        }
        void ensureConnected().catch((connectError) => {
          console.error("[ConversationTabView] reconnect after send failure:", {
            error: connectError,
          })
        })
      }

      // Pin the tab if it was a temporary preview (single-click opened)
      if (ownTab && !ownTab.isPinned) {
        pinTab(tabId)
      }

      const pluginContext = usePluginComposerContext.getState().entries[tabId]
      const deferredPlugin = pluginContext?.deferred
        ? pluginContext.selected
        : undefined
      const persistedId = dbConvIdRef.current
      if (persistedId) {
        // Existing-tab path: row already exists, send immediately with the
        // conversation_id pinned so the backend reuses our row instead of
        // creating a duplicate.
        rememberSubmittedDraft(draft, selectedModeIdArg)
        const sending = prepareDeferredPluginForSend(tabId, deferredPlugin)
          .then(() =>
            lifecycleSend(draft, selectedModeIdArg, {
              folderId,
              conversationId: persistedId,
              // The backend echoes this as the broadcast UserMessage's message_id,
              // so viewers' synthesized user turn dedups against our own optimistic
              // turn by exact id (and never suppresses a different sender's prompt).
              clientMessageId: optimisticTurn.id,
              onTurnInProgress,
              onModeError: onModeRejected,
              onError: onSendError,
            })
          )
          .catch((error) => {
            onSendError(error)
            return false
          })
        if (needsImageFallback) {
          return sending.then(onImageAnalysisRejected)
        }
        return sending.then(
          (accepted) => accepted || turnBounced || transientConnectionBounced
        )
      }

      // New-tab path: create the DB row first, then send with the new id
      // pinned. This prevents the backend's send_prompt_linked from racing
      // us to create its own conversation row. A folderless chat draft creates
      // via createChatConversation (reusing the eager scratch dir) and binds to
      // its hidden chat folder; every other step — the optimistic turn
      // appended above, the inline lifecycleSend, the rollback — is identical to
      // a normal new conversation. This is the whole point of the fix: after the
      // scratch dir exists, chat mode shares the normal send path and never
      // depends on the flush-on-connect queue to deliver its first prompt.
      if (createConversationPendingRef.current) {
        return needsImageFallback ? Promise.resolve(false) : undefined
      }
      createConversationPendingRef.current = true
      const title = getPromptDraftDisplayText(
        draft,
        sharedT("attachedResources")
      ).slice(0, 80)
      const createAndSend = async (): Promise<boolean> => {
        try {
          const saved = await createAndBind(title)
          if (!saved) return false
          const { id: newConversationId, folderId: sendFolderId } = saved
          const confirmedModel = conn.configOptions?.find(isModelConfigOption)
          if (confirmedModel?.kind.type === "select") {
            // 发送使用会话已确认的模型，历史记录的串行写入不阻塞首条消息。
            void persistConfirmedModel(
              confirmedModel.kind.current_value,
              newConversationId
            ).catch((error) => {
              console.error(
                "[ConversationTabView] persist new conversation model failed",
                { conversationId: newConversationId, error }
              )
            })
          }

          // Now that the row exists, kick off the actual prompt with the
          // conversation_id pinned so the backend adopts our row instead of
          // creating a duplicate one.
          try {
            await prepareDeferredPluginForSend(tabId, deferredPlugin)
          } catch (error) {
            onSendError(error)
            return false
          }
          rememberSubmittedDraft(draft, selectedModeIdArg)
          const accepted = await lifecycleSend(draft, selectedModeIdArg, {
            folderId: sendFolderId,
            conversationId: newConversationId,
            clientMessageId: optimisticTurn.id,
            onTurnInProgress,
            onModeError: onModeRejected,
            onError: onSendError,
          })
          return needsImageFallback
            ? onImageAnalysisRejected(accepted)
            : accepted || turnBounced || transientConnectionBounced
        } catch (e) {
          console.error("[ConversationTabView] create conversation:", e)
          // A failed create (chat OR normal) must fully restore the pre-send
          // state, not strand the user behind a blank panel:
          //   1. drop the optimistic turn (no ghost stuck in awaiting_persist),
          //   2. return syncState to idle,
          //   3. setHasSentMessage(false) → re-enters welcome mode (otherwise the
          //      welcome screen never returns and the list is empty),
          //   4. re-seed the draft text — message-input clears it synchronously on
          //      send, so without this the user's prompt is lost on failure,
          //   5. surface the error in a toast so it isn't silent.
          removeOptimisticTurn(effectiveConversationId, optimisticTurn.id)
          setSyncState(effectiveConversationId, "idle")
          setHasSentMessage(false)
          const draftText = draft.displayText.trim()
          if (draftText) {
            saveMessageInputDraft(draftStorageKey, draftText)
          }
          if (mountedRef.current) {
            toast.error(tWelcome("createConversationFailed"))
          }
          return false
        } finally {
          createConversationPendingRef.current = false
        }
      }
      const pending = createAndSend()
      return pending
    },
    [
      appendOptimisticTurn,
      removeOptimisticTurn,
      mqEnqueue,
      mqRemove,
      outboxFlushPending,
      submitQueuedInput,
      queueBeforeReady,
      showSubmittedMessage,
      recordLocalAcceptedInputs,
      enqueueAgentDraft,
      queueBehavior,
      conn.isViewer,
      mqRequeueItemFront,
      mqGetQueueLength,
      createAndBind,
      agentsLoaded,
      promptConnectionReady,
      effectiveConversationId,
      canResumeOffline,
      queuedConnectionId,
      reconnectQueue,
      ensureConnected,
      ensureSelectedModelReady,
      contextWindowPending,
      draftModelUnavailable,
      modelSelectionFailed,
      forkPendingRef,
      draftStorageKey,
      folderId,
      hasPersistedConversation,
      handleModeError,
      lifecycleSend,
      rememberSubmittedDraft,
      pinTab,
      selectedAgent,
      setSyncState,
      sharedT,
      ownTab,
      tWelcome,
      tAgentInput,
      tabId,
      usableAgentCount,
      conn.connectionId,
      conn.configOptions,
      visibleAgentInputs,
      conn.promptCapabilities.image,
      workingDirForConnection,
      persistConfirmedModel,
      setSideOpen,
      t,
      tConfig,
    ]
  )

  const handleAutoContinuationContinue = useCallback(async () => {
    const continuation = visibleAutoContinuation
    if (!continuation || continuation.phase !== "needs_user_action") return
    const text = tAutoContinuation("continuePrompt")
    const accepted = await handleSend(
      {
        blocks: [{ type: "text", text }],
        displayText: text,
      },
      selectedModeId
    )
    if (accepted !== false) {
      setDismissedContinuationGeneration(continuation.source_generation)
    }
  }, [handleSend, selectedModeId, tAutoContinuation, visibleAutoContinuation])

  const handleAutoContinuationStop = useCallback(() => {
    if (!visibleAutoContinuation) return
    setDismissedContinuationGeneration(
      visibleAutoContinuation.source_generation
    )
  }, [visibleAutoContinuation])

  const handlePromptingSubmit = useCallback(
    (
      draft: PromptDraft,
      selectedModeIdArg: string | null,
      behavior: MessageQueueBehavior
    ) => {
      const enqueuePrompt = (prepared: PromptDraft) =>
        enqueueAgentDraft(
          prepared,
          selectedModeIdArg,
          conn.isViewer && behavior === "interrupt" ? "queue" : behavior
        )
      const packageRef = draft.skillPackage
      if (!packageRef) return enqueuePrompt(draft)
      const toastId = packageRef.hiddenFromDisplay
        ? undefined
        : toast.loading(
            `正在准备技能包 ${packageRef.slug}@${packageRef.version}`
          )
      return prepareScenarioPackage(
        packageRef,
        selectedAgent,
        workingDirForConnection
      )
        .then(() => {
          if (toastId !== undefined) {
            toast.success(`技能包 ${packageRef.slug} 已就绪`, { id: toastId })
          }
          return enqueuePrompt({ ...draft, skillPackage: undefined })
        })
        .catch((error) => {
          toast.error("技能包准备失败", {
            id: toastId,
            description: scenarioPackageErrorMessage(
              error,
              selectedAgent,
              (agentType) =>
                tWelcome("agentNotReady", {
                  agent: getAgentDisplayName(agentType),
                  path: tWelcome("agentsSettingsPath"),
                })
            ),
          })
          return false
        })
    },
    [
      enqueueAgentDraft,
      conn.isViewer,
      selectedAgent,
      tWelcome,
      workingDirForConnection,
    ]
  )

  const handleDeleteAgentInput = useCallback(
    (messageId: string) => {
      const connectionId = conn.connectionId
      const conversationId = dbConvIdRef.current
      if (!connectionId || conversationId == null) return
      void deleteAgentInput(connectionId, conversationId, messageId)
        .then(() => forgetAcceptedAgentInput(messageId))
        .catch((error) => {
          console.error("[agent-input] delete failed", { messageId, error })
          toast.error(tAgentInput("deleteFailed"))
        })
    },
    [conn.connectionId, forgetAcceptedAgentInput, tAgentInput]
  )

  const handleRetryAgentInput = useCallback(
    (messageId: string) => {
      const connectionId = conn.connectionId
      const conversationId = dbConvIdRef.current
      if (!connectionId || conversationId == null) return
      void retryAgentInput(connectionId, conversationId, messageId).catch(
        (error) => {
          console.error("[agent-input] retry failed", { messageId, error })
          toast.error(tAgentInput("retryFailed"))
        }
      )
    },
    [conn.connectionId, tAgentInput]
  )

  const handleQueueRetry = useCallback(
    (messageId: string) => {
      if (requestsBlocked || accountStatus !== "authenticated") return
      const item = msgQueue.find((candidate) => candidate.id === messageId)
      if (!item || !mqContains(messageId)) return
      if (msgQueueHeadId === messageId) resetQueueWait()
      if (modelSelectionFailed && failedModel && msgQueueHeadId === messageId) {
        setFailedModel(null)
        updateRequestedModel(failedModel)
      }
      retryQueueSetup()
      if (item.blocked) mqUpdateItem(messageId, item.draft)
    },
    [
      accountStatus,
      failedModel,
      modelSelectionFailed,
      mqContains,
      mqUpdateItem,
      msgQueue,
      msgQueueHeadId,
      requestsBlocked,
      resetQueueWait,
      retryQueueSetup,
      updateRequestedModel,
    ]
  )

  const handleReorderAgentInputs = useCallback(
    async (orderedIds: string[]) => {
      const connectionId = conn.connectionId
      const conversationId = dbConvIdRef.current
      if (!connectionId || conversationId == null) return
      try {
        await reorderAgentInputs(connectionId, conversationId, orderedIds)
      } catch (error) {
        console.error("[agent-input] reorder failed", { orderedIds, error })
        toast.error(tAgentInput("reorderFailed"))
        throw error
      }
    },
    [conn.connectionId, tAgentInput]
  )

  const handleForceAgentInputsThrough = useCallback(
    (messageId: string, expectedPrefixIds: string[]) => {
      const connectionId = conn.connectionId
      const conversationId = dbConvIdRef.current
      if (!connectionId || conversationId == null) return
      void forceAgentInputsThrough(
        connectionId,
        conversationId,
        messageId,
        expectedPrefixIds
      ).catch((error) => {
        console.error("[agent-input] safe force failed", {
          messageId,
          expectedPrefixIds,
          error,
        })
        toast.error(tAgentInput("safeForceFailed"))
      })
    },
    [conn.connectionId, tAgentInput]
  )

  // Sync handleSend ref for auto-send effect (declared before handleSend)
  usePluginWindowContext({
    tabId,
    conversationId: dbConversationId,
    agentType: selectedAgent,
    modelId: draftConfigValues.model,
    options: connectionConfigOptions,
    send: (draft) =>
      connStatus === "prompting"
        ? handlePromptingSubmit(draft, selectedModeId, queueBehavior)
        : handleSend(draft, selectedModeId),
  })

  useEffect(() => {
    handleSendRef.current = handleSend
  }, [handleSend])

  const executeForkSend = useCallback(
    async (draft: PromptDraft, selectedModeIdArg?: string | null) => {
      try {
        const forked = await fork()
        mqEnqueue(draft, selectedModeIdArg ?? null, { blocked: !forked })
      } catch (err) {
        toast.error(
          t("forkSessionFailed", {
            error: toErrorMessage(err),
          })
        )
        // 分叉失败保留待发送内容，由用户重试，避免自动发送到原会话。
        mqEnqueue(draft, selectedModeIdArg ?? null, { blocked: true })
      }
    },
    [fork, mqEnqueue, t]
  )

  const handleForkSend = useCallback(
    (draft: PromptDraft, selectedModeIdArg?: string | null) => {
      if (forkPendingRef.current) return false
      void executeForkSend(draft, selectedModeIdArg)
      return true
    },
    [executeForkSend, forkPendingRef]
  )

  const handleForkSession = useCallback(
    async (target?: ForkTarget) => {
      try {
        if (await fork(target)) toast.success(t("forkSessionSuccess"))
      } catch (error) {
        toast.error(
          t("forkSessionFailed", {
            error: toErrorMessage(error),
          })
        )
      }
    },
    [fork, t]
  )

  const handleOpenAgentsSettings = useCallback(() => {
    openSettingsWindow("agents", { agentType: selectedAgent }).catch((err) => {
      console.error(
        "[ConversationTabView] failed to open settings window:",
        err
      )
    })
  }, [selectedAgent])

  // Manual agent switch only updates local draft state. The single source of
  // truth for (dis)connecting is `useConnectionLifecycle`'s auto-connect
  // effect: when `selectedAgent` changes, the hook re-fires `connect()`,
  // which internally disconnects the old agent's connection at the same
  // contextKey before creating the new one (acp-connections-context.tsx).
  // Doing the disconnect+reconnect here too would race the lifecycle path:
  // a late-returning disconnect would dispatch CONNECTION_REMOVED by
  // contextKey and wipe the new connection's frontend state, leaving a
  // backend orphan.
  const handleAgentSelect = useCallback(
    (nextAgentType: AgentType) => {
      if (nextAgentType === selectedAgentRef.current) return
      if (dbConvIdRef.current) return

      setDraftAgentType(nextAgentType)
      setModeId(getSavedModeId(nextAgentType))
      setDraftConfigValues(
        getSavedPrefsForConnect(nextAgentType).configValues ?? {}
      )
      // Real user click — clear the provisional flag so TabProvider's
      // correction effect leaves this tab alone.
      confirmDraftAgent(tabId, nextAgentType)
    },
    [confirmDraftAgent, tabId]
  )

  // AgentSelector auto-fallback: the requested default agent was missing
  // or unavailable, so it picked a substitute on its own. Sync local UI
  // state (so the connection points at the right agent immediately) but
  // mark the tab as still provisional — TabProvider's correction effect
  // will re-resolve against the folder's saved default once all three
  // hydration gates are open, and overwrite this substitute if needed.
  const handleAgentFallback = useCallback(
    (nextAgentType: AgentType) => {
      if (nextAgentType === selectedAgentRef.current) return
      if (dbConvIdRef.current) return

      setDraftAgentType(nextAgentType)
      setModeId(getSavedModeId(nextAgentType))
      setDraftConfigValues(
        getSavedPrefsForConnect(nextAgentType).configValues ?? {}
      )
      setDraftAgentFromFallback(tabId, nextAgentType)
    },
    [setDraftAgentFromFallback, tabId]
  )

  const handleModeChange = useCallback(
    (newModeId: string) => {
      setModeId(newModeId)
      // Persist mode selection to localStorage immediately
      const modes = fixedOptions.modes
      if (modes) {
        saveModePreference(selectedAgent, {
          ...modes,
          current_mode_id: newModeId,
        })
      }
    },
    [fixedOptions.modes, selectedAgent]
  )

  const handleConfigOptionChange = useCallback(
    (configId: string, valueId: string, behaviorModelId?: string) => {
      retryContextWindow()
      if (configId === "model") {
        manualModelSelectionRef.current = valueId
        setModelReapplyAttempt((current) =>
          current?.target === valueId ? current : null
        )
        console.info("[ConversationTabView] selected session model", {
          agentType: selectedAgent,
          model: valueId,
          connectionId: conn.connectionId,
        })
        setFailedModel(null)
        updateRequestedModel(valueId)
        setDraftModel(valueId)
        return
      }
      setDraftConfigValues((current) => ({
        ...current,
        [configId]: valueId,
      }))
      const option = fixedOptions.config_options.find(
        (item) => item.id === configId
      )
      const modelId =
        behaviorModelId ??
        draftConfigValues.model ??
        (fixedModelOption?.kind.type === "select"
          ? fixedModelOption.kind.current_value
          : null)
      if (
        ((option && isReasoningConfigOption(option)) ||
          isContextBudgetConfigId(configId)) &&
        modelId
      ) {
        saveModelConfigPreference(selectedAgent, modelId, configId, valueId)
      } else {
        saveConfigPreference(selectedAgent, configId, valueId)
      }
    },
    [
      draftConfigValues.model,
      conn.connectionId,
      fixedModelOption,
      fixedOptions.config_options,
      retryContextWindow,
      selectedAgent,
      setDraftModel,
      updateRequestedModel,
    ]
  )

  const handleAnswerQuestion = useCallback(
    (answer: string) => {
      if (connStatus !== "connected" || !ensureSelectedModelReady()) {
        return Promise.reject(new Error("Question response is unavailable"))
      }
      const optimisticTurn: MessageTurn = {
        id: `optimistic-${randomUUID()}`,
        role: "user",
        blocks: [{ type: "text", text: answer }],
        timestamp: new Date().toISOString(),
      }
      const draft: PromptDraft = {
        blocks: [{ type: "text", text: answer }],
        displayText: answer,
      }
      appendOptimisticTurn(
        effectiveConversationId,
        optimisticTurn,
        optimisticTurn.id
      )
      setSendSignal((prev) => prev + 1)
      setSyncState(effectiveConversationId, "awaiting_persist")
      rememberSubmittedDraft(draft)
      return lifecycleSend(draft, null, {
        clientMessageId: optimisticTurn.id,
        onError: (error) => {
          removeOptimisticTurn(effectiveConversationId, optimisticTurn.id)
          throw error
        },
        // Rejected because a turn was already in flight — roll back the
        // optimistic turn and re-queue so it isn't stranded or lost.
        onTurnInProgress: () => {
          lastFlushBounceAtRef.current = Date.now()
          removeOptimisticTurn(effectiveConversationId, optimisticTurn.id)
          // A direct answer (never dequeued from the queue) re-queues at the
          // TAIL — it was sent after any already-queued items, so FIFO keeps it
          // behind them. (Only the auto-flush path, whose draft WAS the head,
          // re-queues at the front.)
          mqEnqueue(draft, null)
        },
      }).then(() => undefined)
    },
    [
      appendOptimisticTurn,
      removeOptimisticTurn,
      mqEnqueue,
      connStatus,
      effectiveConversationId,
      ensureSelectedModelReady,
      lifecycleSend,
      rememberSubmittedDraft,
      setSyncState,
    ]
  )

  // Answer a blocking multiple-choice `ask_user_question`. Routes straight to
  // the dedicated answer endpoint (NOT a prompt) so it resolves the parked tool
  // call; the backend broadcasts `question_resolved` to clear the card on every
  // client.
  const handleAnswerAskQuestion = useCallback(
    (questionId: string, answer: QuestionAnswer) =>
      acpActions.answerQuestion(tabId, questionId, answer),
    [acpActions, tabId]
  )

  const handleRespondChannelConfirmation = useCallback(
    (confirmationId: string, confirmed: boolean) =>
      acpActions.respondChannelConfirmation(tabId, confirmationId, confirmed),
    [acpActions, tabId]
  )

  const [editingStoredInput, setEditingStoredInput] =
    useState<AgentInputItem | null>(null)
  const editingLocal = msgQueue.find((item) => item.id === mqEditingItemId)
  const editingQueueDraftText =
    editingStoredInput?.payload.display_text ??
    editingLocal?.draft.displayText ??
    null
  const editingQueueDraftBlocks =
    editingStoredInput?.payload.blocks ?? editingLocal?.draft.blocks ?? null

  const handleQueueEdit = useCallback(
    (id: string) => {
      setEditingStoredInput(
        visibleAgentInputs.find(
          (item) =>
            item.id === id &&
            (item.status === "waiting" || item.status === "fallback_queued")
        ) ?? null
      )
      mqStartEditing(id)
    },
    [visibleAgentInputs, mqStartEditing]
  )

  const handleQueueCancelEdit = useCallback(() => {
    setEditingStoredInput(null)
    mqCancelEditing()
  }, [mqCancelEditing])

  const handleSaveQueueEdit = useCallback(
    async (draft: PromptDraft) => {
      if (!mqEditingItemId) return false
      if (!editingStoredInput) {
        try {
          mqUpdateItem(mqEditingItemId, draft)
          return true
        } catch {
          reportDraftStorageError()
          return false
        }
      }
      if (!conn.connectionId) return false
      try {
        await reviseAgentInput(
          conn.connectionId,
          editingStoredInput.conversation_id,
          editingStoredInput.id,
          {
            action: "edit",
            payload: { blocks: draft.blocks, display_text: draft.displayText },
          }
        )
        handleQueueCancelEdit()
        return true
      } catch (error) {
        console.error("[agent-input] edit failed", {
          messageId: editingStoredInput.id,
          error,
        })
        toast.error(tAgentInput("editFailed"))
        return false
      }
    },
    [
      conn.connectionId,
      editingStoredInput,
      handleQueueCancelEdit,
      mqEditingItemId,
      mqUpdateItem,
      reportDraftStorageError,
      tAgentInput,
    ]
  )

  const showDraftHeader =
    !directChat &&
    (!hasPersistedConversation ||
      (pluginPreparedDraft &&
        !detail?.turns.length &&
        !hasLiveResponseContent)) &&
    !hasSentMessage
  const chat = useProjectChat()
  const inProject = chat?.tabId === tabId
  const isWelcomeMode = showDraftHeader && !inProject
  const assistantVisible = !inProject || chat.visible

  const handleQuickAction = useCallback(
    (payload: ComposerInjectContent) => {
      if (payload.model) {
        const modelOption =
          fixedOptions.config_options.find(isModelConfigOption)
        const candidates = modelOption
          ? [
              ...modelOption.kind.options,
              ...modelOption.kind.groups.flatMap((group) => group.options),
            ]
          : []
        const bound = candidates.find((item) => item.value === payload.model)
        if (!bound) {
          toast.error("案例指定模型不可用", {
            description: `当前 Agent 无法使用 ${payload.model}，请检查模型权限或切换 Agent 后重试。`,
          })
          return false
        }
        handleConfigOptionChange("model", bound.value)
      }
      setQuickActionInject(payload)
      return true
    },
    [fixedOptions.config_options, handleConfigOptionChange]
  )

  useEffect(() => {
    if (hasPersistedConversation || !ownTab?.pendingComposerText) return
    setQuickActionInject({ text: ownTab.pendingComposerText })
  }, [hasPersistedConversation, ownTab?.pendingComposerText])

  const handleQuickActionConsumed = useCallback(() => {
    setQuickActionInject(null)
    consumePendingComposerText(tabId)
  }, [consumePendingComposerText, tabId])

  const canShowDetailErrorActions =
    hasPersistedConversation && dbConversationId != null && !!folder
  const imageSessionId =
    dbConversationId != null
      ? `conversation-${dbConversationId}`
      : conn.connectionId
        ? `connection-${conn.connectionId}`
        : undefined
  const handleReloadDetail = useCallback(() => {
    if (dbConversationId == null) return
    // Clear the ACP load failure so canAutoConnect re-enables and the next
    // auto-connect attempt is allowed to retry session/load. The mirror
    // effect above syncs this back into the runtime session as null.
    if (acpLoadError) {
      acpActions.clearAcpLoadError(tabId)
    }
    refetchDetail(effectiveConversationId)
  }, [
    acpActions,
    acpLoadError,
    dbConversationId,
    effectiveConversationId,
    refetchDetail,
    tabId,
  ])
  // Open (or re-activate) the singleton draft tab BEFORE closing the failing
  // tab. closeTab auto-creates a replacement draft when it removes the last
  // tab, and `openNewConversationTab` reads `rawTabsRef.current` which
  // wouldn't yet reflect either pending update if we closed first — the
  // singleton check would miss the replacement and we'd end up with two
  // drafts. Doing it in this order means the second `setTabs` (closeTab)
  // runs against the result of the first.
  const handleOpenNewSession = useCallback(() => {
    if (!folder) return
    // Retry-from-error: user wants a fresh draft in the same conversation
    // context, so inherit the active tab's agent when the folder has no
    // pinned default.
    openNewConversationTab(folder.id, workingDirForConnection ?? folder.path, {
      inheritFromActive: true,
    })
    closeTabAfterDraftOpened(tabId)
  }, [folder, openNewConversationTab, tabId, workingDirForConnection])

  const handleContinueWithContext = useCallback(async () => {
    if (dbConversationId == null || !folder || contextPrimerLoading) return
    setContextPrimerLoading(true)
    try {
      const primer = await getConversationContextPrimer(dbConversationId)
      setContextPrimerLoading(false)
      openNewConversationTab(
        folder.id,
        workingDirForConnection ?? folder.path,
        {
          inheritFromActive: true,
          folderDefaultAgent: selectedAgent,
          initialComposerText: primer.text,
        }
      )
      closeTabAfterDraftOpened(tabId)
    } catch (error) {
      console.error("[ConversationDetailPanel] build context primer:", error)
      toast.error(t("continueContextFailed"))
      setContextPrimerLoading(false)
    }
  }, [
    contextPrimerLoading,
    dbConversationId,
    folder,
    openNewConversationTab,
    selectedAgent,
    t,
    tabId,
    workingDirForConnection,
  ])

  const messageListNode = isVisible ? (
    <MessageListView
      showMessageNav={!inProject}
      verificationEntries={
        brandFeatures("side-question") ? verificationEntries : undefined
      }
      onUiAsk={async (text) => {
        const accepted = await handleSend({
          blocks: [{ type: "text", text }],
          displayText: text,
        })
        if (accepted === false)
          throw new Error("UI follow-up could not be sent")
      }}
      activityContextKey={tabId}
      conversationId={effectiveConversationId}
      artifactConversationId={dbConversationId}
      agentType={selectedAgent}
      modelName={currentModelName(connectionConfigOptions)}
      modelOptions={connectionConfigOptions}
      connStatus={connStatus}
      isActive={isActive && assistantVisible}
      sendSignal={sendSignal}
      sessionStats={effectiveSessionStats}
      detailLoading={detailLoading}
      detailError={detailError}
      acpLoadError={acpLoadError}
      hideEmptyState={
        !directChat && (!hasPersistedConversation || hasSentMessage)
      }
      onReload={canShowDetailErrorActions ? handleReloadDetail : undefined}
      onNewSession={
        canShowDetailErrorActions ? handleOpenNewSession : undefined
      }
      onContinueWithContext={
        canShowDetailErrorActions ? handleContinueWithContext : undefined
      }
      continueWithContextLoading={contextPrimerLoading}
      onCancel={handleCancel}
      isAwaitingUserInput={Boolean(
        conn.pendingPermission ||
        conn.pendingQuestion ||
        conn.pendingAskQuestion ||
        conn.pendingChannelConfirmation
      )}
      scrollPositionRef={messageScrollPositionRef}
      editMessage={
        sideEligible && conn.supportsFork && hasPersistedConversation
          ? async (target) => {
              try {
                return await fork(target)
              } catch (error) {
                if (error instanceof EditSendError && target.edit) {
                  mqEnqueue(
                    {
                      displayText: target.edit.text,
                      blocks: error.blocks ?? [
                        { type: "text", text: target.edit.text },
                      ],
                    },
                    null,
                    { blocked: true }
                  )
                  toast.error(error.message)
                }
                throw error
              }
            }
          : undefined
      }
      editDisabled={
        !canFork ||
        connStatus !== "connected" ||
        msgQueue.length > 0 ||
        forkPending
      }
      sessionActions={
        conn.supportsFork && hasPersistedConversation
          ? (target) => {
              if (
                target &&
                !["claude_code", "codex", "open_code"].includes(selectedAgent)
              )
                return null
              return (
                <SessionForkButton
                  onFork={() => void handleForkSession(target ?? undefined)}
                  disabled={!canFork || msgQueue.length > 0 || forkPending}
                  pending={
                    forkPending &&
                    forkPendingMessageId === (target?.messageId ?? null)
                  }
                />
              )
            }
          : undefined
      }
    />
  ) : null

  // Live-feedback bar gating + the "agent never read your note" resend fallback.
  // Enqueue rather than `handleSend`: this fallback fires on a turn-end race
  // where the backend already reports no active turn but the frontend may still
  // read `connStatus === "prompting"`, and `handleSend` no-ops unless
  // "connected" — which would silently drop the note. The message queue holds it
  // (visible above the composer) and auto-flushes when the turn completes, so
  // the user's note is never lost.
  const feedbackEnabled = useFeedbackEnabled()
  const resendFeedbackAsPrompt = useCallback(
    (text: string) => {
      mqEnqueue(
        { blocks: [{ type: "text", text }], displayText: text },
        selectedModeId
      )
    },
    [mqEnqueue, selectedModeId]
  )
  const feedback = useSessionFeedback({
    connectionId: conn.connectionId,
    connStatus,
    enabled: feedbackEnabled,
    onResendAsPrompt: resendFeedbackAsPrompt,
  })

  useEffect(() => {
    const protectedState =
      hasUnsavedDraft ||
      msgQueue.length > 0 ||
      mqEditingItemId != null ||
      outboxFlushPending != null
    acpActions.setPendingInputProtection(tabId, protectedState)
    return () => acpActions.setPendingInputProtection(tabId, false)
  }, [
    acpActions,
    hasUnsavedDraft,
    mqEditingItemId,
    msgQueue.length,
    outboxFlushPending,
    tabId,
  ])

  const runtimeTaskActions = {
    onCancelLoop: acpLoadError
      ? undefined
      : (task: RuntimeTask) =>
          setPendingSideInject({
            scope: sideScope,
            content: {
              text: tRuntimeTasks(
                task.native_id === "dynamic"
                  ? "cancelDynamicMessage"
                  : "cancelCronMessage",
                { id: task.native_id }
              ),
              append: true,
            },
          }),
    onMessage: acpLoadError
      ? undefined
      : (task: RuntimeTask) =>
          setPendingSideInject({
            scope: sideScope,
            content: {
              text:
                task.kind === "subagent"
                  ? tRuntimeTasks("messageToChild", {
                      title: task.title,
                    })
                  : tRuntimeTasks("messageToTask"),
              append: true,
            },
          }),
  }

  const retainHiddenInput = hasEphemeralDraft || mqEditingItemId != null
  useProjectInput(tabId, {
    queued: msgQueue.length > 0 || outboxFlushPending != null,
    ephemeral: retainHiddenInput || hasUnsavedDraft,
  })
  if (!isVisible && !retainHiddenInput) {
    return <div className="h-full" aria-hidden="true" />
  }

  const kind = detail?.summary.kind
  const supportsBots =
    brandFeatures("bot-groups") &&
    (!kind || kind === "regular" || kind === "chat")
  return (
    <ConversationShell
      bots={{
        enabled: supportsBots,
        visible: isVisible && isDocumentVisible && assistantVisible,
        readOnly:
          !!conn.isViewer ||
          mqEditingItemId != null ||
          Boolean(acpLoadError) ||
          pluginPreparedDraft,
        conversationId: dbConversationId,
        ensureConversation: ensureBotConversation,
        onSent: () => {
          if (inProject && chat.quick) chat.sent()
          pinTab(tabId)
          setSendSignal((prev) => prev + 1)
          void refreshConversations()
        },
      }}
      activityContextKey={tabId}
      conversationTitle={isWelcomeMode ? undefined : ownTab?.title}
      runtimeConnectionId={conn.connectionId}
      conversationId={effectiveConversationId}
      shareConversationId={dbConversationId}
      canResumeOffline={canResumeOffline}
      canManageChildren={!conn.isViewer}
      onReconnect={reconnect}
      onSideQuestion={sideEligible ? sideQuestion.ask : undefined}
      onSelectionAction={sideEligible ? selectForSide : undefined}
      sideInject={sideInject}
      onSideInjectConsumed={consumeSideInject}
      sidePanel={
        <SideQuestionPanel
          key={sideScope}
          side={sideQuestion}
          promoteDisabled={mqEditingItemId != null}
          onPromote={(text) =>
            setPendingSideInject({
              scope: sideScope,
              content: { text, append: true },
            })
          }
        />
      }
      persistentTask={<PersistentTaskStrip {...runtimeTaskActions} />}
      topBanner={
        <>
          <BackgroundTasksChip contextKey={tabId} />
          {!isSilentModelSwitch && (
            <SessionConfigStaleBanner contextKey={tabId} />
          )}
        </>
      }
      status={connStatus}
      usageStats={effectiveSessionStats}
      promptCapabilities={conn.promptCapabilities}
      defaultPath={workingDirForConnection}
      agentName={getAgentDisplayName(selectedAgent)}
      pendingPermission={conn.pendingPermission}
      pendingQuestion={conn.pendingQuestion}
      pendingAskQuestion={conn.pendingAskQuestion}
      pendingChannelConfirmation={conn.pendingChannelConfirmation}
      autoContinuation={visibleAutoContinuation}
      onAutoContinuationContinue={handleAutoContinuationContinue}
      onAutoContinuationStop={handleAutoContinuationStop}
      onFocus={handleFocus}
      onSend={handleSend}
      onCancel={handleCancel}
      onRespondPermission={handleRespondPermission}
      onAnswerQuestion={handleAnswerQuestion}
      onAnswerAskQuestion={handleAnswerAskQuestion}
      onRespondChannelConfirmation={handleRespondChannelConfirmation}
      modes={connectionModes}
      configOptions={connectionConfigOptions}
      selectedModeId={selectedModeId}
      onModeChange={handleModeChange}
      onConfigOptionChange={handleConfigOptionChange}
      onModelListOpen={handleModelListOpen}
      agentType={selectedAgent}
      availableCommands={connectionCommands}
      attachmentTabId={tabId}
      imageSessionId={imageSessionId}
      stageAttachmentsInWorkingDir={ownTab?.isChat === true}
      draftStorageKey={draftStorageKey}
      onEphemeralDraftChange={setHasEphemeralDraft}
      hideInput={isWelcomeMode || Boolean(acpLoadError)}
      runtimeTasks={
        <RuntimeTaskPanel
          connectionId={conn.connectionId}
          conversationId={effectiveConversationId}
          {...runtimeTaskActions}
        />
      }
      feedbackList={
        <>
          {outboxFlushPending && (
            <div
              role="status"
              className="flex gap-2 pb-1 text-xs text-muted-foreground"
            >
              <span className="shrink-0">{tAgentInput("dispatching")}</span>
              <span className="truncate">
                {outboxFlushPending.draft.displayText}
              </span>
            </div>
          )}
          {feedback.showList && <FeedbackNotesDisplay notes={feedback.notes} />}
        </>
      }
      onAddFeedback={feedback.featureEnabled ? feedback.openDialog : undefined}
      feedbackAddDisabled={!feedback.canSubmit}
      agentInputs={visibleAgentInputs}
      onDeleteAgentInput={handleDeleteAgentInput}
      onRetryAgentInput={handleRetryAgentInput}
      onReorderAgentInputs={handleReorderAgentInputs}
      onForceAgentInputsThrough={handleForceAgentInputsThrough}
      onSendAgentInputNow={conn.isViewer ? undefined : handleSendAgentInputNow}
      isActive={isActive && assistantVisible}
      showActiveFlow={showActiveFlow}
      queue={queueForDisplay}
      submittingInput={outboxFlushPending}
      queueActivity={queueActivity}
      onEnqueue={handlePromptingSubmit}
      onQueueReorder={mqReorder}
      onQueueEdit={handleQueueEdit}
      onQueueDelete={mqRemove}
      onQueueRetry={handleQueueRetry}
      onQueueSendNow={handleQueueSendNow}
      queueBehavior={queueBehavior}
      onQueueBehaviorChange={setQueueBehavior}
      editingItemId={mqEditingItemId}
      editingDraftText={editingQueueDraftText}
      editingDraftBlocks={editingQueueDraftBlocks}
      isEditingQueueItem={mqEditingItemId != null}
      onSaveQueueEdit={handleSaveQueueEdit}
      onCancelQueueEdit={handleQueueCancelEdit}
      onForkSend={
        canFork && !forkPending && !forkSendBlockedByQueue(msgQueue.length)
          ? handleForkSend
          : undefined
      }
    >
      {isWelcomeMode ? (
        <WelcomeLayout>
          <WelcomeHero />
          <QuickActions
            onSelect={handleQuickAction}
            refreshKey={`${tabId}:${conversationId ?? "draft"}`}
          />
          <div className={welcomeComposerStyles.group}>
            <AgentSelector
              variant="welcome"
              defaultAgentType={selectedAgent}
              onSelect={handleAgentSelect}
              onFallback={handleAgentFallback}
              onOpenAgentsSettings={handleOpenAgentsSettings}
              disabled={hasSentMessage || dbConversationId != null}
            />
            <ConversationRequestStatus contextKey={tabId} />
            <ConversationChatInput
              // composerConnStatus (not connStatus): a chat draft mid-reconnect
              // reads "connecting" until the connection's cwd matches, while
              // submissions continue entering this tab's queue.
              status={composerConnStatus}
              usageStats={effectiveSessionStats}
              promptCapabilities={conn.promptCapabilities}
              defaultPath={workingDirForConnection}
              agentName={getAgentDisplayName(selectedAgent)}
              onFocus={handleFocus}
              onSend={handleSend}
              onCancel={handleCancel}
              responseStarted={hasLiveResponseContent}
              modes={connectionModes}
              configOptions={connectionConfigOptions}
              selectedModeId={selectedModeId}
              onModeChange={handleModeChange}
              onConfigOptionChange={handleConfigOptionChange}
              onModelListOpen={handleModelListOpen}
              agentType={selectedAgent}
              availableCommands={connectionCommands}
              attachmentTabId={tabId}
              imageSessionId={imageSessionId}
              stageAttachmentsInWorkingDir={ownTab?.isChat === true}
              draftStorageKey={draftStorageKey}
              onEphemeralDraftChange={setHasEphemeralDraft}
              isActive={isActive}
              showActiveFlow={showActiveFlow}
              queue={queueForDisplay}
              queueActivity={queueActivity}
              onEnqueue={handlePromptingSubmit}
              onQueueSendNow={handleQueueSendNow}
              queueBehavior={queueBehavior}
              onQueueBehaviorChange={setQueueBehavior}
              onQueueReorder={mqReorder}
              onQueueEdit={handleQueueEdit}
              onQueueDelete={mqRemove}
              onQueueRetry={handleQueueRetry}
              editingItemId={mqEditingItemId}
              editingDraftText={editingQueueDraftText}
              editingDraftBlocks={editingQueueDraftBlocks}
              isEditingQueueItem={mqEditingItemId != null}
              onSaveQueueEdit={handleSaveQueueEdit}
              onCancelQueueEdit={handleQueueCancelEdit}
              onSideQuestion={sideEligible ? sideQuestion.ask : undefined}
              onAddFeedback={
                feedback.featureEnabled ? feedback.openDialog : undefined
              }
              feedbackAddDisabled={!feedback.canSubmit}
              injectContent={quickActionInject ?? sideInject}
              onInjectConsumed={
                quickActionInject
                  ? handleQuickActionConsumed
                  : consumeSideInject
              }
              flush
              tall
              placeholder={tWelcome("composerPlaceholder")}
            />
          </div>
        </WelcomeLayout>
      ) : (
        messageListNode
      )}
      <FeedbackDialog
        open={feedback.dialogOpen}
        onOpenChange={(open) => {
          if (open) feedback.openDialog()
          else feedback.closeDialog()
        }}
        onSubmit={feedback.submit}
        submitting={feedback.submitting}
        agentName={getAgentDisplayName(selectedAgent)}
      />
    </ConversationShell>
  )
})

interface ConversationTabMountProps {
  tab: TabItem
  groupId: string
  index: number
  selectedTabId: string | undefined
  activeTabId: string | null
  groupVisible: boolean
  canTile: boolean
  multipleVisible: boolean
  folderPath?: string
  reloadSignal: number
  setTabRef: (tabId: string, element: HTMLDivElement | null) => void
  switchTab: (tabId: string) => void
}

function ConversationTabMount({
  tab,
  groupId,
  index,
  selectedTabId,
  activeTabId,
  groupVisible,
  canTile,
  multipleVisible,
  folderPath,
  reloadSignal,
  setTabRef,
  switchTab,
}: ConversationTabMountProps) {
  const t = useTranslations("Folder.conversation")
  const active = tab.id === activeTabId
  const chat = useProjectChat()
  const visible = canTile || tab.id === selectedTabId
  return (
    <div
      ref={(element) => setTabRef(tab.id, element)}
      className={cn(
        canTile
          ? cn(
              "relative h-full min-w-[24rem] flex-1 overflow-hidden",
              index > 0 && "border-l border-border"
            )
          : visible
            ? "h-full"
            : "absolute inset-0 invisible pointer-events-none"
      )}
      onPointerDownCapture={
        visible && !active ? () => switchTab(tab.id) : undefined
      }
    >
      {multipleVisible && active && (
        <span className="sr-only">{t("activeConversationIndicator")}</span>
      )}
      <ProjectChat.Provider value={chat?.tabId === tab.id ? chat : null}>
        <ConversationTabView
          tabId={tab.id}
          conversationId={tab.conversationId}
          agentType={tab.agentType}
          workingDir={tab.workingDir ?? folderPath}
          isActive={active}
          isVisible={groupVisible && visible}
          showActiveFlow={multipleVisible && active}
          reloadSignal={reloadSignal}
          groupId={groupId}
        />
      </ProjectChat.Provider>
    </div>
  )
}

interface ConversationGroupShellProps {
  groupId: string
  rect: GroupRect
  tabs: TabItem[]
  selectedTabId: string | undefined
  activeTabId: string | null
  groupVisible: boolean
  showStrip: boolean
  tileMode: boolean
  dragOver: boolean
  folderPaths: ReadonlyMap<number, string>
  reloadByTabId: Record<string, number>
  setTabRef: (tabId: string, element: HTMLDivElement | null) => void
  switchTab: (tabId: string) => void
}

const FULL_GROUP_RECT: GroupRect = { x: 0, y: 0, w: 100, h: 100 }

function ConversationGroupShell({
  groupId,
  rect,
  tabs,
  selectedTabId,
  activeTabId,
  groupVisible,
  showStrip,
  tileMode,
  dragOver,
  folderPaths,
  reloadByTabId,
  setTabRef,
  switchTab,
}: ConversationGroupShellProps) {
  const canTile = tileMode && tabs.length > 1
  return (
    <div
      data-conv-group-shell={groupId}
      className={cn(
        "absolute flex min-h-0 flex-col overflow-hidden",
        !groupVisible && "invisible pointer-events-none"
      )}
      style={{
        left: `${rect.x}%`,
        top: `${rect.y}%`,
        width: `${rect.w}%`,
        height: `${rect.h}%`,
      }}
    >
      <div className={showStrip ? "h-10 shrink-0" : "hidden"}>
        {showStrip && <TabBar groupId={groupId} />}
      </div>
      <div className="relative min-h-0 flex-1 overflow-hidden">
        <ScrollArea
          x={canTile ? "scroll" : "hidden"}
          y="hidden"
          className="h-full w-full"
        >
          <div
            className={cn(
              "relative h-full",
              canTile && "flex min-w-full flex-row"
            )}
          >
            {tabs.map((tab, index) => (
              <ConversationTabMount
                key={tab.id}
                tab={tab}
                groupId={groupId}
                index={index}
                selectedTabId={selectedTabId}
                activeTabId={activeTabId}
                groupVisible={groupVisible}
                canTile={canTile}
                multipleVisible={showStrip || canTile}
                folderPath={folderPaths.get(tab.folderId)}
                reloadSignal={reloadByTabId[tab.id] ?? 0}
                setTabRef={setTabRef}
                switchTab={switchTab}
              />
            ))}
          </div>
        </ScrollArea>
        {dragOver && (
          <div className="pointer-events-none absolute inset-0 z-20 bg-primary/5 ring-2 ring-inset ring-primary/30" />
        )}
      </div>
    </div>
  )
}

export function ConversationDetailPanel() {
  const t = useTranslations("Folder.conversation")
  const tStatus = useTranslations("Folder.statusLabels")
  const tExport = useTranslations("Folder.conversation.exportLabels")
  const tDetails = useTranslations("Folder.sessionDetails")
  const {
    completeTurn: runtimeCompleteTurn,
    removeConversation: runtimeRemoveConversation,
  } = useConversationRuntimeActions()
  const { activeFolder: folder } = useActiveFolder()
  const conversations = useAppWorkspaceStore((s) => s.conversations)
  const allFolders = useAppWorkspaceStore((s) => s.allFolders)
  const tabs = useTabStore((s) => s.tabs)
  const activeTabId = useTabStore((s) => s.activeTabId)
  const groupLayout = useTabStore((s) => s.groupLayout)
  const groupOf = useTabStore((s) => s.groupOf)
  const groupSelection = useTabStore((s) => s.groupSelection)
  const tileByGroup = useTabStore((s) => s.tileByGroup)
  const dragOverGroupId = useTabStore((s) => s.tabDrag?.overGroupId ?? null)
  const {
    openChatModeTab,
    closeTab,
    switchTab,
    onPreviewTabReplaced,
    resizeGroupSplit,
    endTabDrag,
  } = useTabActions()
  const isMobile = useIsMobile()
  const { isConversations } = useWorkbenchRoute()
  const visible = useBrandVisibility()
  const { newConversation } = useProjectActions()
  const { disconnect: disconnectByKey } = useAcpActions()
  const { addTask, updateTask } = useTaskContext()
  const [reloadByTabId, setReloadByTabId] = useState<Record<string, number>>({})
  const [detailsOpen, setDetailsOpen] = useState(false)

  const exportLabels = useMemo<ExportLabels>(
    () => ({
      untitledConversation: tExport("untitledConversation"),
      agent: tExport("agent"),
      model: tExport("model"),
      status: tExport("status"),
      started: tExport("started"),
      updated: tExport("updated"),
      tokens: tExport("tokens"),
      duration: tExport("duration"),
      inputTokens: tExport("inputTokens"),
      outputTokens: tExport("outputTokens"),
      cacheRead: tExport("cacheRead"),
      cacheWrite: tExport("cacheWrite"),
      user: tExport("user"),
      assistant: tExport("assistant"),
      system: tExport("system"),
      toolResult: tExport("toolResult"),
      toolError: tExport("toolError"),
      statusLabels: {
        in_progress: tStatus("in_progress"),
        pending_review: tStatus("pending_review"),
        completed: tStatus("completed"),
        cancelled: tStatus("cancelled"),
      },
    }),
    [tExport, tStatus]
  )

  // Disconnect the old connection immediately when a preview tab is replaced
  useEffect(() => {
    return onPreviewTabReplaced((replacedTabId) => {
      disconnectByKey(replacedTabId, "preview_replaced").catch(() => {})
    })
  }, [onPreviewTabReplaced, disconnectByKey])

  // Background turn_complete handler: for conversations not open in tabs.
  // Subscribes via the context's primary `acp://event` listener (single
  // physical Tauri/WebSocket subscription, plus seq dedup from Phase 3b).
  // `useAcpEvent` stabilizes handler identity internally, so the callback
  // can read closure values directly — no caller-side refs needed.
  useAcpEvent(
    useCallback(
      (envelope: EventEnvelope) => {
        if (envelope.type !== "turn_complete") return

        const runtimeConversationId = getConversationIdByExternalIdFromStore(
          envelope.session_id
        )
        // Event-time read: fresher than a render capture ("`conversations`
        // may lag the tab update on fast turns" below applies to the render
        // snapshot; getState() narrows that window).
        const summary = useAppWorkspaceStore
          .getState()
          .conversations.find(
            (item) => item.external_id === envelope.session_id
          )
        const matchedConversationId =
          runtimeConversationId ?? summary?.id ?? null
        if (!matchedConversationId) return

        // Match against every identifier the panel may carry for the same
        // runtime session — otherwise this background handler races the
        // panel's own completeTurn effect and double-promotes streamingTurns
        // into localTurns (visible as a duplicated assistant message until
        // the conversation is reopened from DB).
        //
        // Invariant: `tab.runtimeConversationId` is only set when the panel's
        // effectiveConversationId differs from its bound conversationId, i.e.
        // for new conversations whose session lives under a virtual (negative)
        // id. `dbId2` is always a real DB id, so a runtimeConversationId vs.
        // dbId2 comparison is unreachable and intentionally omitted.
        // `conversations` may lag the tab update on fast turns, so dbId2
        // alone (without the runtime id branch) is not a reliable signal.
        const dbId2 = summary?.id
        const isOpenInTabs = tabs.some(
          (tab) =>
            tab.conversationId === matchedConversationId ||
            tab.runtimeConversationId === matchedConversationId ||
            (dbId2 != null && tab.conversationId === dbId2)
        )
        if (isOpenInTabs) return

        // Promote liveMessage + optimisticTurns to localTurns immediately
        runtimeCompleteTurn(matchedConversationId)

        // If tab was closed while agent was responding, clean up now.
        // Event-time read: fresh via getState(), no reactive subscription.
        const session = getRuntimeSession(matchedConversationId)
        if (session?.pendingCleanup) {
          runtimeRemoveConversation(matchedConversationId)
        }
      },
      [tabs, runtimeCompleteTurn, runtimeRemoveConversation]
    )
  )

  const hasNoTabs = tabs.length === 0 && !activeTabId
  const activeConversationTab = useMemo(
    () =>
      tabs.find(
        (tab) => tab.id === activeTabId && tab.conversationId != null
      ) ?? null,
    [tabs, activeTabId]
  )
  const canReloadActiveConversation = activeConversationTab != null
  const handleReloadActiveConversation = useCallback(() => {
    if (!activeConversationTab) return
    setReloadByTabId((prev) => ({
      ...prev,
      [activeConversationTab.id]: (prev[activeConversationTab.id] ?? 0) + 1,
    }))
  }, [activeConversationTab])

  const [contextMenuSelectedText, setContextMenuSelectedText] = useState("")
  const savedSelectionRangeRef = useRef<Range | null>(null)
  const isContextMenuOpenRef = useRef(false)

  const handleContextMenuOpenChange = useCallback((open: boolean) => {
    isContextMenuOpenRef.current = open
    if (!open) {
      savedSelectionRangeRef.current = null
      return
    }
    const selection = window.getSelection()
    const text = selection?.toString() ?? ""
    setContextMenuSelectedText(text)
    savedSelectionRangeRef.current =
      selection && selection.rangeCount > 0 && !selection.isCollapsed
        ? selection.getRangeAt(0).cloneRange()
        : null
  }, [])

  const handleContextMenuTriggerPointerDown = useCallback(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      if (event.button !== 2) return
      const selection = window.getSelection()
      if (selection && !selection.isCollapsed) {
        event.preventDefault()
      }
    },
    []
  )

  useEffect(() => {
    const handler = () => {
      if (!isContextMenuOpenRef.current) return
      const range = savedSelectionRangeRef.current
      if (!range) return
      if (
        !document.contains(range.startContainer) ||
        !document.contains(range.endContainer)
      ) {
        savedSelectionRangeRef.current = null
        return
      }
      const selection = window.getSelection()
      if (!selection) return
      if (selection.toString().length > 0) return
      selection.removeAllRanges()
      selection.addRange(range)
    }
    document.addEventListener("selectionchange", handler)
    return () => document.removeEventListener("selectionchange", handler)
  }, [])

  const handleCopySelectedText = useCallback(async () => {
    if (!contextMenuSelectedText) return
    const ok = await copyTextFromMenu(contextMenuSelectedText)
    if (ok) {
      toast.success(t("copyTextSuccess"))
    } else {
      toast.error(t("copyTextFailed"))
    }
  }, [contextMenuSelectedText, t])

  const handleNewConversation = useCallback(() => {
    void newConversation()
  }, [newConversation])

  const handleCloseActiveTab = useCallback(() => {
    if (!activeTabId) return
    closeTab(activeTabId)
  }, [activeTabId, closeTab])

  // Narrow reactive reads for the ACTIVE conversation only — a background
  // conversation's streaming token no longer re-renders this panel. `canExport`
  // keys on the tab's persisted `conversationId`; the session-details
  // resolution keys on `runtimeConversationId ?? conversationId` (a brand-new
  // conversation streams under a virtual runtime id whose live stats differ), so
  // the two are subscribed SEPARATELY — collapsing them to one lookup would
  // diverge during the virtual→persisted reconciliation window.
  const activeExportConversationId =
    activeConversationTab?.conversationId ?? null
  const canExport = useConversationRuntimeStore(
    (s) =>
      activeExportConversationId != null &&
      s.byConversationId.get(activeExportConversationId)?.detail != null
  )

  // Resolve the active conversation's summary + live token usage the same way
  // the tab view renders them — a new conversation streams under a virtual
  // `runtimeConversationId` with its usage on `sessionStats`. Extracted so the
  // resolution is unit-tested (see active-session-details.test.ts).
  const activeRuntimeId =
    activeConversationTab?.runtimeConversationId ??
    activeConversationTab?.conversationId ??
    null
  const activeRuntimeSession = useConversationRuntimeStore((s) =>
    activeRuntimeId != null
      ? (s.byConversationId.get(activeRuntimeId) ?? null)
      : null
  )
  const {
    summary: activeSessionSummary,
    stats: activeSessionStats,
    model: activeSessionModel,
  } = resolveActiveSessionDetails(
    activeConversationTab,
    // resolveActiveSessionDetails reads only `getSession(runtimeId)`, and its
    // internal `runtimeId` equals `activeRuntimeId` (identical computation), so
    // resolving that single pre-selected session is exact.
    (id) => (id === activeRuntimeId ? activeRuntimeSession : null),
    conversations
  )

  const getExportData = useCallback(() => {
    if (!activeConversationTab?.conversationId) return null
    const session = getRuntimeSession(activeConversationTab.conversationId)
    if (!session?.detail) return null
    return {
      summary: session.detail.summary,
      turns: session.detail.turns,
      sessionStats: session.detail.session_stats,
      labels: exportLabels,
    }
  }, [activeConversationTab, exportLabels])

  const handleExportMarkdown = useCallback(async () => {
    const data = getExportData()
    if (!data) return
    try {
      const result = await exportAsMarkdown(data)
      if (result === "saved") toast.success(t("exportSuccess"))
      // "cancelled": user dismissed the Save dialog — stay silent,
      // matching the downloadImage / workspace-download conventions.
    } catch (err) {
      toast.error(t("exportFailed"))
      console.error("[ConversationDetailPanel] export markdown:", err)
    }
  }, [getExportData, t])

  const handleExportHtml = useCallback(async () => {
    const data = getExportData()
    if (!data) return
    try {
      const result = await exportAsHtml(data)
      if (result === "saved") toast.success(t("exportSuccess"))
    } catch (err) {
      toast.error(t("exportFailed"))
      console.error("[ConversationDetailPanel] export html:", err)
    }
  }, [getExportData, t])

  const handleExportImage = useCallback(async () => {
    const data = getExportData()
    if (!data) return
    const taskId = `export-image-${Date.now()}`
    addTask(taskId, t("exportImage"))
    updateTask(taskId, { status: "running" })
    try {
      const result = await exportAsImage(data)
      updateTask(taskId, { status: "completed" })
      if (result === "saved") toast.success(t("exportSuccess"))
    } catch (err) {
      updateTask(taskId, { status: "failed" })
      if (err instanceof ExportTooLongError) {
        toast.error(t("exportImageTooLong"))
      } else {
        toast.error(t("exportFailed"))
      }
      console.error("[ConversationDetailPanel] export image:", err)
    }
  }, [getExportData, t, addTask, updateTask])

  // Ensure no-tab state is immediately bridged to a real new-conversation tab.
  useEffect(() => {
    if (!folder) return

    if (hasNoTabs) {
      openChatModeTab({ intent: "initialize" })
    }
  }, [folder, hasNoTabs, openChatModeTab])

  const { groups: groupRects, handles: groupHandles } = useMemo(
    () => computeRects(groupLayout),
    [groupLayout]
  )
  const orderedGroupIds = useMemo(() => leafIds(groupLayout), [groupLayout])
  const isSplit = orderedGroupIds.length > 1
  const projectView = useProjectChat() !== null
  const singleGroup = isMobile || projectView
  const desktopSplit = isSplit && !singleGroup
  const activeGroupId = activeTabId
    ? groupOfTab(groupOf, groupLayout, activeTabId)
    : orderedGroupIds[0]
  const tabsByGroup = useMemo(() => {
    const grouped = new Map<string, TabItem[]>()
    for (const groupId of orderedGroupIds) grouped.set(groupId, [])
    for (const tab of tabs) {
      const groupId = groupOfTab(groupOf, groupLayout, tab.id)
      grouped.get(groupId)?.push(tab)
    }
    return grouped
  }, [groupLayout, groupOf, orderedGroupIds, tabs])
  const folderPaths = useMemo(
    () => new Map(allFolders.map((item) => [item.id, item.path])),
    [allFolders]
  )
  const tileTabRefs = useRef<Map<string, HTMLDivElement | null>>(new Map())
  const groupContainerRef = useRef<HTMLDivElement | null>(null)
  const setTabRef = useCallback(
    (tabId: string, element: HTMLDivElement | null) => {
      if (element) tileTabRefs.current.set(tabId, element)
      else tileTabRefs.current.delete(tabId)
    },
    []
  )

  useEffect(() => {
    for (const groupId of orderedGroupIds) {
      if (projectView || (isMobile && groupId !== activeGroupId)) continue
      if (!tileByGroup[groupId]) continue
      const selected = groupSelection[groupId]
      if ((tabsByGroup.get(groupId)?.length ?? 0) < 2 || !selected) continue
      tileTabRefs.current.get(selected)?.scrollIntoView({
        behavior: "smooth",
        inline: "center",
        block: "nearest",
      })
    }
  }, [
    activeGroupId,
    groupSelection,
    isMobile,
    projectView,
    orderedGroupIds,
    tabsByGroup,
    tileByGroup,
  ])

  useEffect(() => {
    const drag = useTabStore.getState().tabDrag
    if (drag && !tabs.some((tab) => tab.id === drag.tabId)) endTabDrag()
  }, [endTabDrag, tabs])

  if (hasNoTabs) {
    return null
  }

  return (
    <>
      <ContextMenu onOpenChange={handleContextMenuOpenChange}>
        <ContextMenuTrigger asChild>
          <div
            ref={groupContainerRef}
            className="relative h-full min-h-0 overflow-hidden"
            onPointerDown={handleContextMenuTriggerPointerDown}
          >
            {orderedGroupIds.map((groupId) => (
              <ConversationGroupShell
                key={groupId}
                groupId={groupId}
                rect={
                  singleGroup
                    ? FULL_GROUP_RECT
                    : (groupRects.get(groupId) ?? FULL_GROUP_RECT)
                }
                tabs={tabsByGroup.get(groupId) ?? []}
                selectedTabId={groupSelection[groupId]}
                activeTabId={activeTabId}
                groupVisible={
                  isConversations && (!singleGroup || groupId === activeGroupId)
                }
                showStrip={desktopSplit}
                tileMode={!projectView && !!tileByGroup[groupId]}
                dragOver={dragOverGroupId === groupId}
                folderPaths={folderPaths}
                reloadByTabId={reloadByTabId}
                setTabRef={setTabRef}
                switchTab={switchTab}
              />
            ))}
            {desktopSplit &&
              groupHandles.map((handle) => (
                <GroupSplitHandle
                  key={`${handle.splitId}:${handle.index}`}
                  handle={handle}
                  containerRef={groupContainerRef}
                  onResize={resizeGroupSplit}
                />
              ))}
          </div>
        </ContextMenuTrigger>
        <ContextMenuContent>
          <ContextMenuItem
            disabled={!contextMenuSelectedText}
            onSelect={handleCopySelectedText}
          >
            <Copy className="h-4 w-4" />
            {t("copyText")}
          </ContextMenuItem>
          <ContextMenuSeparator />
          {visible("conversations.new") && (
            <ContextMenuItem onSelect={handleNewConversation}>
              <SquarePen className="h-4 w-4" />
              {t("newConversation")}
            </ContextMenuItem>
          )}
          <ContextMenuSub>
            <ContextMenuSubTrigger disabled={!canExport}>
              <Download className="h-4 w-4" />
              {t("exportConversation")}
            </ContextMenuSubTrigger>
            <ContextMenuSubContent>
              <ContextMenuItem onSelect={handleExportImage}>
                <FileImage className="h-4 w-4" />
                {t("exportImage")}
              </ContextMenuItem>
              <ContextMenuItem onSelect={handleExportMarkdown}>
                <FileText className="h-4 w-4" />
                {t("exportMarkdown")}
              </ContextMenuItem>
              <ContextMenuItem onSelect={handleExportHtml}>
                <FileCode className="h-4 w-4" />
                {t("exportHtml")}
              </ContextMenuItem>
            </ContextMenuSubContent>
          </ContextMenuSub>
          <ContextMenuItem
            disabled={!canReloadActiveConversation}
            onSelect={handleReloadActiveConversation}
          >
            <RefreshCw className="h-4 w-4" />
            {t("reload")}
          </ContextMenuItem>
          <ContextMenuItem
            disabled={!activeSessionSummary}
            onSelect={() => setDetailsOpen(true)}
          >
            <Info className="h-4 w-4" />
            {tDetails("menuLabel")}
          </ContextMenuItem>
          <ContextMenuSeparator />
          <ContextMenuItem
            disabled={!activeTabId}
            onSelect={handleCloseActiveTab}
          >
            <X className="h-4 w-4" />
            {t("closeConversation")}
          </ContextMenuItem>
        </ContextMenuContent>
      </ContextMenu>
      {activeSessionSummary && (
        <SessionDetailsDialog
          open={detailsOpen}
          onOpenChange={setDetailsOpen}
          summary={activeSessionSummary}
          stats={activeSessionStats}
          model={activeSessionModel}
        />
      )}
    </>
  )
}
