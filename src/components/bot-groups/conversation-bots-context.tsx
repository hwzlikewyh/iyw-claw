"use client"

import {
  createContext,
  useContext,
  useRef,
  useState,
  type ReactNode,
} from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { toErrorMessage } from "@/lib/app-error"
import { addConversationBot, removeBotGroupMember } from "@/lib/bot-group-api"
import type { BotProfile } from "@/lib/types"
import { useConversationRoom } from "./use-conversation-room"
import { useBotGroupRunner } from "./use-bot-group-runner"
import { ConversationBotDialog } from "./conversation-bot-dialog"
import { useBoundBotId, useDirectProfile } from "./direct-conversation"

export interface ConversationBotOptions {
  conversationId: number | null
  enabled: boolean
  visible: boolean
  readOnly: boolean
  ensureConversation: (name: string) => Promise<number>
  onSent: () => void
}

type Props = ConversationBotOptions & {
  children: ReactNode
  tabId?: string
  directId?: number
}

function useParticipants(props: Props) {
  const { conversationId, ensureConversation, enabled, visible, readOnly } =
    props
  const catalog = useConversationRoom(conversationId, enabled && visible)
  const direct = useDirectProfile(props.directId, enabled)
  const group = catalog.room
  const topicId = group?.topics[0]?.id ?? null
  const runner = useBotGroupRunner(visible ? topicId : null)
  const [open, setOpen] = useState(false)
  const [saving, setSaving] = useState(false)
  const mutation = useRef(false)
  const [mention, setMention] = useState<BotProfile | null>(null)
  const [quote, setQuote] = useState<string | null>(null)
  const t = useTranslations("BotGroups")
  const change = async (bot: BotProfile, remove: boolean) => {
    if (!enabled || readOnly || mutation.current || (remove && !group)) return
    mutation.current = true
    setSaving(true)
    try {
      const id = conversationId ?? (await ensureConversation(bot.name))
      const updated =
        remove && group
          ? await removeBotGroupMember(group.id, bot.id)
          : await addConversationBot(id, bot.id)
      if (updated.conversationId !== id) throw new Error(t("inviteFailed"))
      catalog.apply(updated)
      if (remove && mention?.id === bot.id) setMention(null)
      if (!remove) setOpen(false)
      toast.success(
        t(remove ? "removedFromChat" : "addedToChat", { name: bot.name })
      )
    } catch (cause) {
      toast.error(toErrorMessage(cause))
    } finally {
      mutation.current = false
      setSaving(false)
    }
  }
  const address = (bot: BotProfile) => {
    if (!readOnly && bot.enabled) setMention(bot)
    setOpen(false)
  }
  return {
    ...catalog,
    direct,
    directId: props.directId,
    enabled,
    ensureConversation,
    conversationId,
    group,
    runner,
    topicId,
    readOnly,
    saving,
    change,
    open,
    setOpen,
    mention,
    quote,
    setQuote,
    address,
    clearMention: () => setMention(null),
    onSent: props.onSent,
  }
}

export type ConversationParticipants = ReturnType<typeof useParticipants>
const ParticipantContext = createContext<ConversationParticipants | null>(null)
export const useConversationBots = () => useContext(ParticipantContext)

function Participants(props: Props) {
  const value = useParticipants(props)
  return (
    <ParticipantContext.Provider value={value}>
      {props.children}
      {!props.directId && value.open && props.visible && !props.readOnly && (
        <ConversationBotDialog participants={value} />
      )}
    </ParticipantContext.Provider>
  )
}

export function ConversationBotsProvider(props: Props) {
  const directId = useBoundBotId(props.tabId, props.conversationId)
  return props.enabled || directId ? (
    <Participants {...props} directId={directId} />
  ) : (
    <>{props.children}</>
  )
}
