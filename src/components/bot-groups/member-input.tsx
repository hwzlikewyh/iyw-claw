"use client"

import type { ComponentProps } from "react"
import { useTranslations } from "next-intl"
import type { ChatInput } from "@/components/chat/chat-input"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import type { BotProfile } from "@/lib/types"
import type { ConversationParticipants } from "./conversation-bots-context"
import { useBotAgentOptions } from "./bot-group-run-prompt"
import { BotGroupRunPanel } from "./bot-group-run-panel"

type InputProps = ComponentProps<typeof ChatInput>

export function ConversationBotActivity({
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

export function useMemberInput(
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
