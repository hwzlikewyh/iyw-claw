"use client"

import { useCallback, useLayoutEffect, useMemo, useRef } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import type {
  SuggestionGroup,
  SuggestionItem,
} from "@/components/chat/composer/suggestion/types"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import { toErrorMessage } from "@/lib/app-error"
import { listBotProfiles } from "@/lib/bot-group-api"
import type { BotProfile } from "@/lib/types"
import type { ConversationParticipants } from "./conversation-bots-context"

export function botSuggestion(bot: BotProfile): SuggestionItem {
  const agent = getAgentDisplayName(bot.agentType)
  return {
    reference: {
      refType: "agent",
      id: `group-member-${bot.id}`,
      label: bot.name,
      uri: null,
      meta: {
        agentType: bot.agentType,
        available: true,
        botAvatar: bot.avatar ?? 0,
      },
    },
    detail: agent,
    keywords: `Bot ${agent} ${bot.description}`,
  }
}

export function useConversationSuggestions(
  joined: SuggestionGroup,
  { change, group, saving }: ConversationParticipants
) {
  const t = useTranslations("BotGroups")
  const join = useRef(change)
  useLayoutEffect(() => {
    join.current = change
  }, [change])
  const members = useMemo<SuggestionGroup>(
    () => ({
      kind: "bot",
      label: t("bot"),
      // 没有成员时不能广播；候选人仅在用户选中后才加入本对话。
      items: joined.items.some(({ reference }) => reference.id !== "group-all")
        ? joined.items
        : [],
    }),
    [joined, t]
  )
  const loadCandidates = useCallback(async (): Promise<SuggestionItem[]> => {
    if (saving) return []
    try {
      const profiles = await listBotProfiles()
      const ids = new Set(group?.members.map(({ bot }) => bot.id))
      return profiles
        .filter((bot) => bot.enabled && !ids.has(bot.id))
        .map((bot) => {
          const item = botSuggestion(bot)
          return {
            ...item,
            detail: `${t("inviteMention")} · ${item.detail}`,
            onInserted: () => void join.current(bot, false),
          }
        })
    } catch (error) {
      toast.error(toErrorMessage(error))
      return []
    }
  }, [group, saving, t])
  return { members, loadCandidates }
}
