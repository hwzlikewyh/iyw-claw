"use client"

import type { ComponentProps, ReactNode } from "react"
import { useTranslations } from "next-intl"
import { ChatInput } from "@/components/chat/chat-input"
import { Button } from "@/components/ui/button"
import type { BotProfile } from "@/lib/types"
import { BotAvatar } from "./bot-avatar"
import {
  useConversationBots,
  type ConversationParticipants,
} from "./conversation-bots-context"
import { useDirectSend } from "./direct-conversation"
import { useMemberInput, ConversationBotActivity } from "./member-input"

export function DirectChatIntro({ children }: { children: ReactNode }) {
  const participants = useConversationBots()
  const t = useTranslations("WorkbenchApps")
  if (!participants?.directId) return children
  const { bot } = participants.direct
  if (!bot?.enabled) return null
  return (
    <div className="mx-auto flex max-w-md flex-col items-center gap-2 px-6 pt-14 pb-8 text-center">
      <BotAvatar
        index={bot.avatar}
        className="mb-2 size-14 bg-primary/10 text-3xl"
      />
      <h2 className="max-w-full truncate text-xl font-semibold">{bot.name}</h2>
      <p className="line-clamp-3 text-sm leading-relaxed break-words text-muted-foreground">
        {bot.description || t("messageBot", { name: bot.name })}
      </p>
    </div>
  )
}

type Props = {
  input: ComponentProps<typeof ChatInput>
  participants: ConversationParticipants
}

type EditorProps = Props & { bot: BotProfile }

function directStatus(participants: ConversationParticipants, bot: BotProfile) {
  const { group, readOnly, runner, loading, error } = participants
  const changed =
    !!group &&
    (group.members.length !== 1 || group.members[0].bot.id !== bot.id)
  const disabled = [error, loading, changed, readOnly, group && !runner.ready]
  return { changed, disabled: disabled.some(Boolean) }
}

function DirectEditor({ input, participants, bot }: EditorProps) {
  const t = useTranslations("WorkbenchApps")
  const options = useMemberInput(bot, participants)
  const { send, busy } = useDirectSend(participants, bot)
  const { runner, error, quote, setQuote } = participants
  const { changed, disabled } = directStatus(participants, bot)
  const blocked = busy || disabled
  return (
    <>
      <div className={input.flush ? "" : "px-4"}>
        <ConversationBotActivity participants={participants} stale={changed} />
        <div
          className="mb-1 flex items-center gap-1.5 px-1 text-xs text-muted-foreground"
          role="status"
        >
          <BotAvatar index={bot.avatar} />
          <strong className="truncate text-foreground">{bot.name}</strong>
          {t(busy ? "sending" : changed ? "wrongGroup" : "direct")}
          {error && (
            <Button size="xs" variant="link" onClick={participants.reload}>
              {t("failed")}
            </Button>
          )}
        </div>
      </div>
      <ChatInput
        {...input}
        {...options}
        placeholder={t("messageBot", { name: bot.name })}
        onSend={blocked ? () => false : send}
        onEnqueue={undefined}
        onInviteBot={undefined}
        injectContent={
          quote ? { text: quote, append: true } : input.injectContent
        }
        onInjectConsumed={quote ? () => setQuote(null) : input.onInjectConsumed}
        blockOfflineSend={blocked}
        status={
          blocked && !runner.activeRuns.length ? null : (options.status ?? null)
        }
      />
    </>
  )
}

export function DirectConversationInput(props: Props) {
  const t = useTranslations("WorkbenchApps")
  const { bot, loading, retry } = props.participants.direct
  if (bot?.enabled) return <DirectEditor {...props} key={bot.id} bot={bot} />
  return (
    <div
      className="p-4 text-center text-sm text-muted-foreground"
      role="status"
    >
      {t(loading ? "loading" : "disabledBot")}
      {!loading && (
        <Button size="sm" variant="link" onClick={retry}>
          {t("retry")}
        </Button>
      )}
    </div>
  )
}
