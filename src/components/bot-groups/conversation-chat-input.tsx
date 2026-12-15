"use client"

import { useMemo, useState, type ComponentProps } from "react"
import { Plus } from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { BotAvatar } from "./bot-avatar"
import { ChatInput } from "@/components/chat/chat-input"
import { GroupComposerContext } from "@/components/chat/composer/group-composer-context"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import {
  draftRecipients,
  groupMention,
  previewMentions,
} from "@/lib/bot-group-mentions"
import { cn } from "@/lib/utils"
import type { BotProfile, PromptDraft } from "@/lib/types"
import {
  useConversationBots,
  type ConversationParticipants,
} from "./conversation-bots-context"
import { useBotSubmission, useGroupMentions } from "./bot-group-composer"
import { useBotAgentOptions } from "./bot-group-run-prompt"
import { BotGroupRunPanel } from "./bot-group-run-panel"
import { useConversationSuggestions } from "./bot-mention-suggestions"

type InputProps = ComponentProps<typeof ChatInput>

function useAudience(participants: ConversationParticipants) {
  const { group } = participants
  const joined = useGroupMentions(group)
  const { members, loadCandidates } = useConversationSuggestions(
    joined,
    participants
  )
  const [addressed, setAddressed] = useState<BotProfile[]>([])
  const bots = useMemo(
    () => group?.members.map(({ bot }) => bot) ?? [],
    [group]
  )
  const known = bots.filter((bot) =>
    addressed.some((item) => item.id === bot.id && item.name === bot.name)
  )
  const targets = known.filter((bot) => bot.enabled)
  const stale =
    known.length !== addressed.length || (known.length > 0 && !targets.length)
  const scope = useMemo(
    () => ({
      includeStandard: true,
      recipientIds: addressed.map(({ id }) => id),
      stale,
      members,
      loadCandidates,
      onDraftChange: (text: string) => {
        if (!bots.length && !addressed.length) return
        setAddressed((prev) => draftRecipients(text, bots, prev))
      },
    }),
    [members, loadCandidates, bots, addressed, stale]
  )
  return { bots, targets, scope, stale }
}

type ParticipantStripProps = {
  participants: ConversationParticipants
  targets: BotProfile[]
  bot: BotProfile | null
  choose: (id: number) => void
}

function ParticipantStrip(props: ParticipantStripProps) {
  const { participants, targets, bot, choose } = props
  const t = useTranslations("BotGroups")
  const members = participants.group?.members ?? []
  if (!members.length) return null
  return (
    <div className="flex min-w-0 items-center gap-1 overflow-x-auto px-1 py-1.5 text-xs text-muted-foreground">
      <span className="shrink-0">
        {t(targets.length ? "replyBy" : "mentionToAsk")}
      </span>
      {members.map(({ bot: item }) => {
        const addressed = targets.some((target) => target.id === item.id)
        return (
          <button
            type="button"
            key={item.id}
            disabled={!item.enabled || participants.saving}
            title={`${item.name} · ${getAgentDisplayName(item.agentType)}`}
            aria-label={t("mentionNamed", { name: item.name })}
            aria-pressed={addressed}
            onClick={() =>
              addressed ? choose(item.id) : participants.address(item)
            }
            className={cn(
              "flex h-7 shrink-0 items-center gap-1 rounded-md px-2 hover:bg-muted disabled:opacity-50",
              addressed && "bg-muted text-foreground",
              bot?.id === item.id && "bg-primary/10 text-primary"
            )}
          >
            <BotAvatar index={item.avatar} />
            <span className="max-w-32 truncate">@{item.name}</span>
          </button>
        )
      })}
      <button
        type="button"
        title={t("invite")}
        aria-label={t("manage")}
        onClick={() => participants.setOpen(true)}
        className="grid size-7 shrink-0 place-content-center rounded-md hover:bg-muted"
      >
        <Plus className="size-3.5" />
      </button>
    </div>
  )
}

function ConversationBotActivity({
  participants,
  stale,
}: {
  participants: ConversationParticipants
  stale: boolean
}) {
  const t = useTranslations("BotGroups")
  const { runner } = participants
  if (participants.saving && !participants.open)
    return (
      <p role="status" className="px-1 py-1 text-xs text-muted-foreground">
        {t("joining")}
      </p>
    )
  if (!participants.topicId) return null
  return (
    <BotGroupRunPanel
      readOnly={participants.readOnly}
      runs={runner.activeRuns}
      snapshots={runner.snapshots}
      error={stale ? t("checkRecipients") : runner.error}
      onStop={runner.stop}
      onPermission={runner.respondPermission}
      onQuestion={runner.answerQuestion}
      onConfirmation={runner.respondConfirmation}
    />
  )
}

function useSubmission(
  participants: ConversationParticipants,
  bot: BotProfile | null,
  { bots, stale }: ReturnType<typeof useAudience>
) {
  const t = useTranslations("BotGroups")
  const { group, runner, topicId } = participants
  const submit = useBotSubmission({ group, runner, topicId, bot })
  return (draft: PromptDraft, mode?: string | null) => {
    const ids = previewMentions(draft.displayText, bots)
    if (
      stale ||
      ((participants.loading || participants.error) &&
        draft.displayText.includes("@"))
    ) {
      toast.error(t("checkRecipients"))
      return false
    }
    if (!ids.length && !bot) return null
    if (
      !bot ||
      !ids.includes(bot.id) ||
      participants.readOnly ||
      participants.saving ||
      !runner.ready
    ) {
      toast.error(t("checkRecipients"))
      return false
    }
    if (runner.activeRuns.length) {
      toast.info(t("waitingForBots"))
      return false
    }
    const accepted = submit(draft, mode, { recipients: ids })
    if (accepted === false) return false
    return accepted.then((ok) => {
      if (ok) participants.onSent()
      return ok
    })
  }
}

export function ConversationChatInput(props: InputProps) {
  const participants = useConversationBots()
  return participants ? (
    <InputWithBots {...props} participants={participants} />
  ) : (
    <ChatInput {...props} />
  )
}

function useMemberInput(
  bot: BotProfile | null,
  { topicId, runner }: ConversationParticipants
): Partial<InputProps> {
  const options = useBotAgentOptions(bot, topicId ?? 0)
  if (!bot) return {}
  const active = runner.activeRuns[0]
  return {
    ...options,
    agentType: bot.agentType,
    agentName: getAgentDisplayName(bot.agentType),
    status: active ? "prompting" : "connected",
    blockOfflineSend: false,
    onCancel: () => {
      if (active) void runner.stop(active.id)
    },
    onForkSend: undefined,
    onSideQuestion: undefined,
    availableCommands: [],
    defaultPath: undefined,
    stageAttachmentsInWorkingDir: false,
    promptCapabilities: { image: true, audio: false, embedded_context: true },
    usageStats: null,
    onAddFeedback: undefined,
  }
}

function submissionProps(
  { onSend, onEnqueue }: InputProps,
  dispatch: ReturnType<typeof useSubmission>,
  addressed: boolean
): Pick<InputProps, "onSend" | "onEnqueue"> {
  return {
    onEnqueue:
      !addressed && onEnqueue
        ? (draft, mode, behavior) =>
            dispatch(draft, mode) ?? onEnqueue(draft, mode, behavior)
        : undefined,
    onSend: (draft, mode) => dispatch(draft, mode) ?? onSend(draft, mode),
  }
}

function InputWithBots({
  participants,
  ...props
}: InputProps & { participants: ConversationParticipants }) {
  const { mention, quote, readOnly } = participants
  const [editingId, choose] = useState<number | null>(null)
  const audience = useAudience(participants)
  const { scope, targets, stale } = audience
  const enabled = !readOnly && !props.isEditingQueueItem
  const bot = enabled
    ? (targets.find((item) => item.id === editingId) ?? targets[0] ?? null)
    : null
  const overrides = useMemberInput(bot, participants)
  const dispatch = useSubmission(participants, bot, audience)
  const inject =
    mention &&
    enabled &&
    scope.members.items.find(
      (item) => item.reference.id === "group-member-" + mention.id
    )?.reference
  return (
    <>
      <div className={props.flush ? "" : "px-4"}>
        <ConversationBotActivity
          participants={participants}
          stale={enabled && stale}
        />
        {enabled && (
          <ParticipantStrip
            participants={participants}
            bot={bot}
            targets={targets}
            choose={choose}
          />
        )}
      </div>
      <GroupComposerContext.Provider value={enabled ? scope : null}>
        <ChatInput
          {...props}
          {...overrides}
          {...submissionProps(props, dispatch, !!bot)}
          onInviteBot={enabled ? () => participants.setOpen(true) : undefined}
          injectContent={
            inject
              ? { ...groupMention(inject.label), member: inject }
              : quote && enabled
                ? { text: quote, append: true }
                : props.injectContent
          }
          onInjectConsumed={
            inject
              ? participants.clearMention
              : quote && enabled
                ? () => participants.setQuote(null)
                : props.onInjectConsumed
          }
        />
      </GroupComposerContext.Provider>
    </>
  )
}
