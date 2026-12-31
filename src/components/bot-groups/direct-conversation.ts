"use client"

import { useEffect, useLayoutEffect, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { useOptionalApps } from "@/components/workbench/apps/provider"
import { getTransport } from "@/lib/transport"
import { toErrorMessage } from "@/lib/app-error"
import { groupMention } from "@/lib/bot-group-mentions"
import { brandVisible } from "@/lib/brand-visibility"
import {
  addConversationBot,
  getConversationBotGroup,
  listBotProfiles,
  startBotGroupRun,
  watchBotGroups,
} from "@/lib/bot-group-api"
import type { BotProfile, PromptDraft } from "@/lib/types"
import { randomUUID } from "@/lib/utils"
import { useReadBotDraft } from "./bot-group-composer"
import { memberPreferences } from "./bot-group-run-prompt"
import type { ConversationParticipants } from "./conversation-bots-context"

export function useBoundBotId(
  tabId: string | undefined,
  conversation: number | null
) {
  const apps = useOptionalApps()
  const match = Object.entries(apps?.preferences.bindings ?? {}).find(
    ([key, binding]) => {
      if (!/^bot:[1-9]\d*$/.test(key)) return false
      if (conversation && binding.conversation)
        return binding.conversation === conversation
      return !!tabId && binding.tab === tabId
    }
  )
  if (match) return Number(match[0].slice("bot:".length))
  // 存储丢失或切换账号时，独立的 Bot 草稿不可变成普通发送。
  return tabId?.startsWith("new-workbench-bot-") ? -1 : undefined
}

export function useDirectProfile(id: number | undefined, enabled: boolean) {
  const [result, setResult] = useState<{
    id: number
    scope: string
    profile?: BotProfile
  }>()
  const [attempt, setAttempt] = useState(0)
  const scope = useOptionalApps()?.scope
  useEffect(() => {
    if (!id || id <= 0 || !scope || !enabled) return
    let closed = false,
      revision = 0
    const reload = async () => {
      const version = ++revision
      const items = await listBotProfiles().catch(() => [])
      if (!closed && version === revision)
        setResult({ id, scope, profile: items.find((bot) => bot.id === id) })
    }
    const dispose = watchBotGroups("catalog", reload)
    return () => {
      closed = true
      dispose()
    }
  }, [attempt, scope, id, enabled])
  const ready = !!id && id > 0 && enabled && !!scope
  const matched = !!result && result.id === id && result.scope === scope
  return {
    bot: ready && matched ? result.profile : undefined,
    loading: ready && !matched,
    retry: () => setAttempt((value) => value + 1),
  }
}

type Check = () => void
function sameRecipient(member: BotProfile, bot: BotProfile) {
  return (
    member.enabled &&
    member.id === bot.id &&
    member.name === bot.name &&
    member.agentType === bot.agentType
  )
}

function sameTopic(selected: number | undefined | null, topic?: number) {
  return !!topic && (!selected || selected === topic)
}

async function getTarget(
  participants: ConversationParticipants,
  bot: BotProfile,
  check: Check
) {
  const conversation =
    participants.conversationId ??
    (await participants.ensureConversation(bot.name))
  check()
  const existing = await getConversationBotGroup(conversation)
  check()
  if (participants.group && !existing) return
  const group = existing ?? (await addConversationBot(conversation, bot.id))
  check()
  if (group.conversationId !== conversation || group.members.length !== 1)
    return
  const topic = group.topics[0]
  if (!sameRecipient(group.members[0].bot, bot)) return
  if (!sameTopic(participants.topicId, topic?.id)) return
  participants.apply(group)
  return { conversation, topicId: topic.id }
}

function useSubmitGuard(participants: ConversationParticipants) {
  const scope = useOptionalApps()?.scope
  const binding = useRef({ revision: 0 })
  const { directId, readOnly, enabled } = participants
  useLayoutEffect(() => {
    const lifetime = binding.current
    return () => {
      lifetime.revision++
    }
  }, [scope, directId, readOnly, enabled])
  const t = useTranslations("WorkbenchApps")
  return () => {
    const current = binding.current.revision
    const backend = getTransport()
    return () => {
      if (
        !scope ||
        readOnly ||
        !enabled ||
        !brandVisible("bot-groups") ||
        binding.current.revision !== current ||
        getTransport() !== backend
      ) {
        throw Error(t("invalidChat"))
      }
    }
  }
}

function directContent(bot: BotProfile, text: string) {
  const prefix = groupMention(bot.name).text
  return text.startsWith(prefix) ? text : prefix + text
}

export function useDirectSend(
  participants: ConversationParticipants,
  bot: BotProfile
) {
  const t = useTranslations("WorkbenchApps")
  const messages = useTranslations("BotGroups")
  const guard = useSubmitGuard(participants)
  const running = useRef(false)
  const [busy, setBusy] = useState(false)
  const read = useReadBotDraft((message) => toast.error(message))
  const { runner, topicId, directId } = participants
  async function send(draft: PromptDraft, mode?: string | null) {
    if (running.current || !bot.enabled || directId !== bot.id) return false
    if (runner.activeRuns.length) {
      toast.info(messages("waitingForBots"))
      return false
    }
    const payload = read(draft)
    if (!payload) return false
    const check = guard()
    const prefs = memberPreferences(bot, topicId ?? 0)
    if (mode) prefs.modeId = mode
    running.current = true
    setBusy(true)
    try {
      check()
      const target = await getTarget(participants, bot, check)
      if (!target) throw Error(t("wrongGroup"))
      check()
      await startBotGroupRun({
        topicId: target.topicId,
        conversationId: target.conversation,
        content: directContent(bot, payload.content),
        preferences: [prefs],
        attachments: payload.attachments,
        clientMessageId: `bot-user-${randomUUID()}`,
      })
      participants.onSent()
      return true
    } catch (cause) {
      toast.error(toErrorMessage(cause))
      return false
    } finally {
      running.current = false
      setBusy(false)
    }
  }
  return { send, busy }
}
