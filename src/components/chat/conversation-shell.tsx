import { useMemo, type ReactNode } from "react"
import { useTranslations } from "next-intl"
import type {
  AgentType,
  AgentInputItem,
  AutoContinuationInfo,
  ConnectionStatus,
  PendingQuestionState,
  PendingChannelConfirmationState,
  PromptCapabilitiesInfo,
  PromptDraft,
  PromptInputBlock,
  QuestionAnswer,
  SessionConfigOptionInfo,
  SessionModeInfo,
  SessionStats,
  AvailableCommandInfo,
} from "@/lib/types"
import type {
  PendingPermission,
  PendingQuestion,
} from "@/contexts/acp-connections-context"
import type { QueuedMessage } from "@/hooks/use-message-queue"
import type { QueueActivity } from "@/hooks/use-queue-setup"
import type { MessageQueueBehavior } from "@/hooks/use-message-queue-preference"
import { Play, X } from "lucide-react"
import { Button } from "@/components/ui/button"
import { AccountRequestsBanner } from "@/components/account/account-points-status"
import {
  ConversationBotsProvider,
  type ConversationBotOptions,
} from "@/components/bot-groups/conversation-bots-context"
import { ConversationChatInput } from "@/components/bot-groups/conversation-chat-input"
import { ConversationRequestStatus } from "@/components/chat/conversation-request-status"
import { PermissionDialog } from "@/components/chat/permission-dialog"
import { QuestionDialog } from "@/components/chat/question-dialog"
import { AskQuestionCard } from "@/components/chat/ask-question-card"
import { ChannelConfirmationCard } from "@/components/chat/channel-confirmation-card"
import { AgentInputDeliveryProvider } from "./agent-input-delivery-context"
import { AgentInputQueueControl } from "./agent-input-queue-control"
import type { ComposerInjectContent } from "@/components/chat/message-input"
import { ConversationPresentationProvider } from "./conversation-presentation-context"
import { ConversationActivityVisibility } from "@/components/message/conversation-activity-visibility"
import { ConversationConnectionAlert } from "./conversation-connection-alert"
import { RuntimeTaskDetailHost } from "./runtime-task-detail-host"
import { PermissionHistory } from "./permission-history"
import {
  TranscriptSelection,
  type SelectionAction,
} from "./transcript-selection"
import { ConversationTaskToolbar } from "./conversation-task-toolbar"
import {
  afterAccepted,
  useProjectChat,
} from "@/components/workbench/apps/project-chat"
import { AssistantLine } from "@/components/workbench/apps/task-line"
import {
  ConversationShareProvider,
  useConversationShare,
} from "@/components/share/conversation-share-context"
import { ConversationSharePanel } from "@/components/share/conversation-share-panel"
import "./conversation-presentation.css"
import "./conversation-execution.css"
import "./conversation-timeline.css"

interface ConversationShellProps {
  bots: ConversationBotOptions
  activityContextKey?: string
  conversationTitle?: string
  runtimeConnectionId?: string | null
  conversationId?: number | null
  canManageChildren?: boolean
  shareConversationId?: number | null
  onReconnect?: () => Promise<void>
  canResumeOffline?: boolean
  status: ConnectionStatus | null
  promptCapabilities: PromptCapabilitiesInfo
  defaultPath?: string
  agentName?: string
  pendingPermission: PendingPermission | null
  pendingQuestion: PendingQuestion | null
  /** Awaiting-answer multiple-choice `ask_user_question`. */
  pendingAskQuestion: PendingQuestionState | null
  interactiveHtml?: ReactNode
  pendingChannelConfirmation: PendingChannelConfirmationState | null
  autoContinuation?: AutoContinuationInfo | null
  onAutoContinuationContinue?: () => void
  onAutoContinuationStop?: () => void
  onFocus: () => void
  onSend: (
    draft: PromptDraft,
    modeId?: string | null
  ) => boolean | void | Promise<boolean>
  onCancel: () => void
  onRespondPermission: (
    requestId: string,
    optionId: string
  ) => void | Promise<void>
  onAnswerQuestion: (answer: string) => void | Promise<void>
  onAnswerAskQuestion: (
    questionId: string,
    answer: QuestionAnswer
  ) => void | Promise<void>
  onRespondChannelConfirmation: (
    confirmationId: string,
    confirmed: boolean
  ) => void | Promise<void>
  children: ReactNode
  modes?: SessionModeInfo[]
  configOptions?: SessionConfigOptionInfo[]
  modeLoading?: boolean
  configOptionsLoading?: boolean
  selectedModeId?: string | null
  onModeChange?: (modeId: string) => void
  onConfigOptionChange?: (
    configId: string,
    valueId: string,
    behaviorModelId?: string
  ) => void
  onModelListOpen?: () => void
  agentType?: AgentType | null
  usageStats?: SessionStats | null
  availableCommands?: AvailableCommandInfo[] | null
  attachmentTabId?: string | null
  imageSessionId?: string
  stageAttachmentsInWorkingDir?: boolean
  draftStorageKey?: string | null
  onEphemeralDraftChange?: (hasEphemeralDraft: boolean) => void
  hideInput?: boolean
  /** Optional read-only live-feedback notes list rendered just above the
   *  composer (see `FeedbackNotesDisplay`). Renders nothing when there are no
   *  notes for the current turn. */
  feedbackList?: ReactNode
  runtimeTasks?: ReactNode
  /** Open the live-feedback dialog from the composer "+" menu (hidden when
   *  omitted / feature off). */
  onAddFeedback?: () => void
  /** Grey out the live-feedback "+" entry when a note can't be sent right now. */
  feedbackAddDisabled?: boolean
  agentInputs?: AgentInputItem[]
  onDeleteAgentInput?: (id: string) => void
  onRetryAgentInput?: (id: string) => void
  onReorderAgentInputs?: (orderedIds: string[]) => Promise<void>
  onForceAgentInputsThrough?: (
    messageId: string,
    expectedPrefixIds: string[]
  ) => void
  onSendAgentInputNow?: (messageId: string) => void
  isActive?: boolean
  /** Show the composer's flowing active-session border (tiled multi-session
   *  active tab only). Threaded straight through to the composer. */
  showActiveFlow?: boolean
  queue?: QueuedMessage[]
  submittingInput?: QueuedMessage | null
  queueActivity?: QueueActivity
  onEnqueue?: (
    draft: PromptDraft,
    modeId: string | null,
    behavior: MessageQueueBehavior
  ) => boolean | void | Promise<boolean>
  onQueueReorder?: (items: QueuedMessage[]) => void
  onQueueEdit?: (id: string) => void
  onQueueDelete?: (id: string) => void
  onQueueRetry?: (id: string) => void
  onQueueSendNow?: (id: string) => void
  queueBehavior?: MessageQueueBehavior
  onQueueBehaviorChange?: (behavior: MessageQueueBehavior) => void
  editingItemId?: string | null
  editingDraftText?: string | null
  editingDraftBlocks?: PromptInputBlock[] | null
  isEditingQueueItem?: boolean
  onSaveQueueEdit?: (draft: PromptDraft) => void | Promise<boolean>
  onCancelQueueEdit?: () => void
  onForkSend?: (draft: PromptDraft, modeId?: string | null) => boolean | void
  /** Optional banner pinned to the top of the panel, above the message area
   *  (e.g. the "restart to apply" config-stale banner). Renders nothing when
   *  omitted. */
  topBanner?: ReactNode
  persistentTask?: ReactNode
  onSelectionAction?: SelectionAction
  sidePanel?: ReactNode
  onSideQuestion?: (question: string) => boolean
  sideInject?: ComposerInjectContent | null
  onSideInjectConsumed?: () => void
}

export function ConversationShell(props: ConversationShellProps) {
  // 等回执期间保留同一条气泡，但已出队的消息不能再编辑或重排。
  const { queue, submittingInput } = props
  const localQueue = useMemo(
    () => (submittingInput ? [submittingInput, ...(queue ?? [])] : queue),
    [queue, submittingInput]
  )
  const awaitingInput = Boolean(
    props.pendingPermission ||
    props.pendingQuestion ||
    props.pendingAskQuestion ||
    props.pendingChannelConfirmation
  )
  return (
    <AgentInputDeliveryProvider
      key={props.activityContextKey ?? props.conversationId}
      items={props.agentInputs}
      localQueue={localQueue}
      status={props.status}
      onDelete={props.onDeleteAgentInput}
      onRetry={props.onRetryAgentInput}
      onReorder={props.onReorderAgentInputs}
      onForceThrough={props.onForceAgentInputsThrough}
      onSendNow={props.onSendAgentInputNow}
      onEdit={props.onQueueEdit}
    >
      <ConversationPresentationProvider
        contextKey={props.activityContextKey}
        connectionId={props.runtimeConnectionId}
        conversationId={props.conversationId}
        status={props.status}
        awaitingInput={awaitingInput}
        canManageChildren={props.canManageChildren}
      >
        <ConversationActivityVisibility
          key={props.activityContextKey ?? props.conversationId}
        >
          <ConversationShareProvider
            conversationId={props.shareConversationId}
            agentType={props.agentType}
          >
            <ConversationBotsProvider
              {...props.bots}
              tabId={props.activityContextKey}
            >
              <ConversationShellContent {...props} />
            </ConversationBotsProvider>
          </ConversationShareProvider>
          <RuntimeTaskDetailHost active={props.isActive !== false} />
        </ConversationActivityVisibility>
      </ConversationPresentationProvider>
    </AgentInputDeliveryProvider>
  )
}

function ConversationShellContent({
  shareConversationId,
  runtimeConnectionId,
  activityContextKey,
  conversationTitle,
  canManageChildren,
  onReconnect,
  canResumeOffline,
  status,
  promptCapabilities,
  defaultPath,
  agentName,
  pendingPermission,
  pendingQuestion,
  pendingAskQuestion,
  interactiveHtml,
  pendingChannelConfirmation,
  autoContinuation = null,
  onAutoContinuationContinue,
  onAutoContinuationStop,
  onFocus,
  onSend,
  onCancel,
  onRespondPermission,
  onAnswerQuestion,
  onAnswerAskQuestion,
  onRespondChannelConfirmation,
  children,
  modes,
  configOptions,
  modeLoading = false,
  configOptionsLoading = false,
  selectedModeId,
  onModeChange,
  onConfigOptionChange,
  onModelListOpen,
  agentType,
  usageStats,
  availableCommands,
  attachmentTabId,
  imageSessionId,
  stageAttachmentsInWorkingDir,
  draftStorageKey,
  onEphemeralDraftChange,
  hideInput = false,
  feedbackList,
  runtimeTasks,
  onAddFeedback,
  feedbackAddDisabled,
  isActive,
  showActiveFlow,
  queue,
  queueActivity,
  onEnqueue,
  onQueueReorder,
  onQueueEdit,
  onQueueDelete,
  onQueueRetry,
  onQueueSendNow,
  queueBehavior,
  onQueueBehaviorChange,
  editingItemId,
  editingDraftText,
  editingDraftBlocks,
  isEditingQueueItem,
  onSaveQueueEdit,
  onCancelQueueEdit,
  onForkSend,
  topBanner,
  persistentTask,
  sidePanel,
  onSelectionAction,
  onSideQuestion,
  sideInject,
  onSideInjectConsumed,
}: ConversationShellProps) {
  const tAcp = useTranslations("Folder.chat.acpConnections")
  const sharing = !!useConversationShare()?.state
  const project = useProjectChat()

  return (
    <div className="relative flex h-full min-h-0 min-w-0">
      <div className="conversation-shell-main relative flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-y-auto">
        <ConversationTaskToolbar
          title={conversationTitle}
          task={persistentTask}
          onSideQuestion={onSideQuestion}
          permissionHistory={
            shareConversationId != null && shareConversationId > 0 ? (
              <PermissionHistory
                key={shareConversationId}
                conversationId={shareConversationId}
                connectionId={runtimeConnectionId}
              />
            ) : undefined
          }
        />
        {!project?.quick && (
          <div className="conversation-top-status shrink-0">{topBanner}</div>
        )}
        {!hideInput && (
          <ConversationConnectionAlert
            status={status}
            onReconnect={onReconnect}
          />
        )}
        <AccountRequestsBanner />
        <TranscriptSelection onAction={onSelectionAction}>
          {children}
        </TranscriptSelection>
        <ConversationSharePanel />

        {/* 待处理卡片共享高度上限，为状态栏和输入框留出空间；输入框菜单可向上展开。 */}
        <div
          className={
            pendingAskQuestion
              ? "max-h-[min(70svh,calc(100dvh-17rem))] min-h-0 min-w-0 shrink-0 overflow-hidden"
              : "max-h-[50%] min-h-0 min-w-0 shrink-0 overflow-y-auto overscroll-contain"
          }
        >
          <PermissionDialog
            permission={pendingPermission}
            onRespond={onRespondPermission}
          />

          <QuestionDialog
            question={pendingQuestion}
            onAnswer={onAnswerQuestion}
          />
          {interactiveHtml}
          {autoContinuation &&
            autoContinuation.phase === "needs_user_action" && (
              <div className="mx-auto w-full max-w-4xl px-4 pb-2">
                <div className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-amber-500/30 bg-amber-500/5 px-3 py-2 text-sm">
                  <span className="min-w-0 text-amber-700 dark:text-amber-300">
                    {tAcp("autoContinuation.needsUserAction")}
                  </span>
                  <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <Button
                      type="button"
                      size="sm"
                      onClick={onAutoContinuationContinue}
                      disabled={!onAutoContinuationContinue}
                    >
                      <Play className="mr-1.5 h-3.5 w-3.5" />
                      {tAcp("autoContinuation.continue")}
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant="ghost"
                      onClick={onAutoContinuationStop}
                      disabled={!onAutoContinuationStop}
                    >
                      <X className="mr-1.5 h-3.5 w-3.5" />
                      {tAcp("autoContinuation.stop")}
                    </Button>
                  </div>
                </div>
              </div>
            )}
          {pendingChannelConfirmation && (
            <div className="mx-auto w-full max-w-4xl px-4">
              <ChannelConfirmationCard
                confirmation={pendingChannelConfirmation}
                onRespond={onRespondChannelConfirmation}
              />
            </div>
          )}
          {pendingAskQuestion && pendingAskQuestion.questions.length > 0 && (
            <div className="mx-auto w-full max-w-4xl px-4">
              <AskQuestionCard
                question={pendingAskQuestion}
                onAnswer={onAnswerAskQuestion}
              />
            </div>
          )}
        </div>

        <div className={sharing ? "hidden" : "shrink-0"}>
          {!project?.quick && runtimeTasks && (
            <div className="conversation-composer-tasks mx-auto w-full max-w-4xl shrink-0 px-4">
              {runtimeTasks}
            </div>
          )}
          {!hideInput && feedbackList && (
            <div className="mx-auto w-full max-w-4xl px-4">{feedbackList}</div>
          )}

          {!hideInput && isActive !== false && <AgentInputQueueControl />}

          {!hideInput && (
            <div className="mx-auto w-full max-w-4xl">
              {project && (
                <AssistantLine
                  tabId={project.tabId}
                  expand={project.quick ? project.expand : undefined}
                  stop={
                    canManageChildren && status === "prompting"
                      ? onCancel
                      : undefined
                  }
                />
              )}
              {activityContextKey && !project && (
                <div className="px-4">
                  <ConversationRequestStatus contextKey={activityContextKey} />
                </div>
              )}
              <ConversationChatInput
                blockOfflineSend={!canResumeOffline}
                status={status}
                promptCapabilities={promptCapabilities}
                defaultPath={defaultPath}
                agentName={agentName}
                onFocus={onFocus}
                onSend={
                  project?.quick
                    ? (draft, mode) =>
                        afterAccepted(onSend(draft, mode), project.sent)
                    : onSend
                }
                onCancel={onCancel}
                modes={modes}
                configOptions={configOptions}
                usageStats={usageStats}
                modeLoading={modeLoading}
                configOptionsLoading={configOptionsLoading}
                selectedModeId={selectedModeId}
                onModeChange={onModeChange}
                onConfigOptionChange={onConfigOptionChange}
                onModelListOpen={onModelListOpen}
                agentType={agentType}
                availableCommands={availableCommands}
                attachmentTabId={attachmentTabId}
                imageSessionId={imageSessionId}
                stageAttachmentsInWorkingDir={stageAttachmentsInWorkingDir}
                draftStorageKey={draftStorageKey}
                onEphemeralDraftChange={onEphemeralDraftChange}
                isActive={isActive}
                showActiveFlow={showActiveFlow}
                queue={queue}
                queueActivity={queueActivity}
                onEnqueue={
                  project?.quick && onEnqueue
                    ? (draft, mode, behavior) =>
                        afterAccepted(
                          onEnqueue(draft, mode, behavior),
                          project.sent
                        )
                    : onEnqueue
                }
                onQueueReorder={onQueueReorder}
                onQueueEdit={onQueueEdit}
                onQueueDelete={onQueueDelete}
                onQueueRetry={onQueueRetry}
                onQueueSendNow={onQueueSendNow}
                queueBehavior={queueBehavior}
                onQueueBehaviorChange={onQueueBehaviorChange}
                editingItemId={editingItemId}
                editingDraftText={editingDraftText}
                editingDraftBlocks={editingDraftBlocks}
                isEditingQueueItem={isEditingQueueItem}
                onSaveQueueEdit={onSaveQueueEdit}
                onCancelQueueEdit={onCancelQueueEdit}
                onForkSend={canResumeOffline ? undefined : onForkSend}
                onSideQuestion={onSideQuestion}
                injectContent={sideInject}
                onInjectConsumed={onSideInjectConsumed}
                onAddFeedback={onAddFeedback}
                feedbackAddDisabled={feedbackAddDisabled}
              />
            </div>
          )}
        </div>
      </div>
      {sidePanel}
    </div>
  )
}
