"use client"

import { useMemo } from "react"
import { useTranslations } from "next-intl"
import { useMessageScroll } from "@/components/message/message-scroll-context"
import type { BotGroupMessage, BotGroupRun } from "@/lib/types"
import { useConversationBots } from "./conversation-bots-context"
import { BotGroupMessageRow } from "./bot-group-chat-view"
import { RunOutcome } from "./bot-group-run-panel"
import {
  botMessageAnchor,
  quoteBotMessage,
  replayControls,
} from "./bot-message-actions"

export type ConversationBotItem = {
  kind: "bot-message"
  key: string
  message: BotGroupMessage
  outcome?: BotGroupRun
}

type NativeItem = {
  kind: "turn" | "typing"
  group?: { timestamp: string }
}

const empty: ConversationBotItem[] = []

export function useBotThreadItems(id: number | null | undefined) {
  const participants = useConversationBots()
  const { messages, historyRuns } =
    (id && participants?.conversationId === id ? participants.runner : null) ??
    {}
  return useMemo(() => {
    if (!messages?.length) return empty
    const outcomes = new Map(
      historyRuns
        ?.filter((run) => run.state === "failed" || run.state === "stopped")
        .map((run) => [run.rootMessageId, run])
    )
    return messages.map(
      (message): ConversationBotItem => ({
        kind: "bot-message",
        key: `bot-message-${message.topicId}-${message.id}`,
        message,
        outcome: outcomes.get(message.id),
      })
    )
  }, [messages, historyRuns])
}

// 保留普通消息本身的先后顺序，Bot 仅作为独立展示项参与列表，跳转和分叉仍使用原始会话。
export function mergeBotThread<T extends NativeItem>(
  turns: T[],
  messages: ConversationBotItem[]
): Array<T | ConversationBotItem> {
  if (!messages.length) return turns
  const result: Array<T | ConversationBotItem> = []
  let index = 0
  for (const turn of turns) {
    const time = turn.group && Date.parse(turn.group.timestamp)
    while (
      time &&
      index < messages.length &&
      Date.parse(messages[index].message.createdAt) < time
    ) {
      result.push(messages[index++])
    }
    result.push(turn)
  }
  for (; index < messages.length; index++) result.push(messages[index])
  return result
}

export function ConversationBotTurn({
  item,
  rootIndex,
}: {
  item: ConversationBotItem
  rootIndex?: number
}) {
  const scroll = useMessageScroll()
  const t = useTranslations("BotGroups")
  const participants = useConversationBots()
  const members = participants?.group?.members
  const { message } = item
  const root =
    message.runId === null
      ? undefined
      : participants?.runner.messages.find(
          (candidate) =>
            candidate.senderKind === "user" && candidate.runId === message.runId
        )
  const editable = participants && !participants.readOnly
  const avatar = members?.find(({ bot }) => bot.id === item.message.botId)?.bot
    .avatar
  return (
    <div
      id={botMessageAnchor(message.id)}
      tabIndex={-1}
      className="mx-auto w-full min-w-0 max-w-4xl py-2"
      data-conversation-bot-message={item.message.id}
    >
      <BotGroupMessageRow
        members={members}
        avatar={avatar}
        message={message}
        controls={replayControls(message, root, {
          jump:
            scroll && rootIndex !== undefined
              ? () => scroll.scrollToIndex(rootIndex, { align: "center" })
              : undefined,
          busy:
            !participants?.runner.ready ||
            participants.saving ||
            participants.runner.sending ||
            !!participants.runner.activeRuns.length,
          send:
            editable && participants.conversationId != null
              ? async (id, content) => {
                  const ok = await participants.runner.replay(id, {
                    content,
                    conversationId: participants.conversationId ?? undefined,
                  })
                  if (ok) participants.onSent()
                  return ok
                }
              : undefined,
          quote: editable
            ? () =>
                participants.setQuote(
                  quoteBotMessage(
                    message,
                    message.botName ??
                      t(
                        message.senderKind === "user"
                          ? "you"
                          : message.senderKind === "bot"
                            ? "bot"
                            : "system"
                      )
                  )
                )
            : undefined,
        })}
      />
      {item.outcome && <RunOutcome run={item.outcome} />}
    </div>
  )
}
