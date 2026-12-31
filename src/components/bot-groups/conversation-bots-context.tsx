"use client"

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { toErrorMessage } from "@/lib/app-error"
import {
  addConversationBot,
  getConversationBotGroup,
  removeBotGroupMember,
  watchBotGroups,
} from "@/lib/bot-group-api"
import type { BotGroup, BotProfile } from "@/lib/types"
import { useBotGroupRunner } from "./use-bot-group-runner"
import { ConversationBotDialog } from "./conversation-bot-dialog"
import { useBoundBotId } from "./direct-conversation"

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

function useRoom(conversationId: number | null, enabled: boolean) {
  const [room, setRoom] = useState<BotGroup | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [loadedId, setLoadedId] = useState<number | null>(null)
  const version = useRef(0)
  const reload = useCallback(async () => {
    if (!conversationId || !enabled) return
    const request = ++version.current
    try {
      const result = await getConversationBotGroup(conversationId)
      if (version.current !== request) return
      setRoom(result)
      setLoadedId(conversationId)
      setError(null)
    } catch (cause) {
      if (request === version.current) setError(toErrorMessage(cause))
    }
  }, [conversationId, enabled])
  useEffect(() => {
    if (!enabled || !conversationId) return
    const dispose = watchBotGroups("catalog", reload)
    window.addEventListener("focus", reload)
    return () => {
      dispose()
      window.removeEventListener("focus", reload)
    }
  }, [conversationId, enabled, reload])
  const apply = (next: BotGroup) => {
    ++version.current
    setRoom(next)
    setLoadedId(next.conversationId ?? null)
    setError(null)
  }
  return {
    room: room?.conversationId === conversationId ? room : null,
    loading: !!conversationId && loadedId !== conversationId && !error,
    reload,
    error,
    apply,
  }
}

function useParticipants(props: Props) {
  const { conversationId, ensureConversation, enabled, visible, readOnly } =
    props
  const catalog = useRoom(conversationId, enabled && visible)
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
