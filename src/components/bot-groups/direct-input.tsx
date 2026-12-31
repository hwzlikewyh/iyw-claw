"use client"

import type { ComponentProps } from "react"
import { useTranslations } from "next-intl"
import { ChatInput } from "@/components/chat/chat-input"
import { Button } from "@/components/ui/button"
import type { BotProfile } from "@/lib/types"
import { BotAvatar } from "./bot-avatar"
import type { ConversationParticipants } from "./conversation-bots-context"
import { useDirectProfile, useDirectSend } from "./direct-conversation"
import { useMemberInput, ConversationBotActivity } from "./member-input"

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
  const { directId, enabled } = props.participants
  const { bot, loading, retry } = useDirectProfile(directId, enabled)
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
