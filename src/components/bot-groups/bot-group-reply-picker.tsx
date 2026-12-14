"use client"

import { AtSign, ChevronDown, Reply, UsersRound } from "lucide-react"
import { useTranslations } from "next-intl"
import { BotAvatar } from "./bot-avatar"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { enabledGroupBots } from "@/lib/bot-group-mentions"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import type { BotGroup, BotProfile } from "@/lib/types"
import type { BotGroupsWorkspace } from "./use-bot-groups-workspace"

interface Props {
  group: BotGroup
  mentions: BotProfile[]
  disabled: boolean
  changeReply: BotGroupsWorkspace["changeReply"]
}

export function BotGroupReplyPicker({
  group,
  mentions,
  disabled,
  changeReply,
}: Props) {
  const t = useTranslations("BotGroups")
  const targets = enabledGroupBots(group)
  const selected =
    group.replyMode === "selected"
      ? targets.find((bot) => bot.id === group.selectedBotId)
      : undefined
  const choice =
    group.replyMode === "selected"
      ? String(selected?.id ?? "")
      : group.replyMode
  const label = mentions.length
    ? mentions.map((bot) => bot.name).join("、")
    : (selected?.name ?? t(`replyModes.${group.replyMode}`))

  function choose(value: string) {
    if (value === "all" || value === "mention") void changeReply(value, null)
    else void changeReply("selected", Number(value))
  }

  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        disabled={disabled}
        aria-label={`${t("replyBy")} ${label}`}
        title={mentions.length ? t("mentionHint") : label}
        className="flex h-7 min-w-0 max-w-full items-center gap-1.5 rounded-md px-1.5 text-xs hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring"
      >
        <Reply className="size-3.5 shrink-0" aria-hidden />
        <span className="shrink-0">{t("replyBy")}</span>
        <span className="max-w-48 truncate font-medium text-foreground">
          {mentions.length ? (
            mentions.map((item) => (
              <span key={item.id} className="inline-flex items-center gap-1">
                <BotAvatar index={item.avatar} />@{item.name}
              </span>
            ))
          ) : (
            <>
              {selected && <BotAvatar index={selected.avatar} />}
              {label}
            </>
          )}
        </span>
        <ChevronDown className="size-3 shrink-0" aria-hidden />
      </DropdownMenuTrigger>
      <DropdownMenuContent
        className="max-h-[60dvh] w-60 overflow-y-auto"
        align="start"
        side="top"
      >
        <DropdownMenuLabel>{t("replyMode")}</DropdownMenuLabel>
        <DropdownMenuRadioGroup value={choice} onValueChange={choose}>
          {targets.map((bot) => (
            <ReplyOption key={bot.id} bot={bot} />
          ))}
          <DropdownMenuSeparator />
          <DropdownMenuRadioItem value="all">
            <UsersRound className="size-4" />
            {t("replyModes.all")}
          </DropdownMenuRadioItem>
          <DropdownMenuRadioItem value="mention">
            <AtSign className="size-4" />
            {t("replyModes.mention")}
          </DropdownMenuRadioItem>
        </DropdownMenuRadioGroup>
        <p className="px-2 py-1.5 text-xs text-muted-foreground">
          {t("mentionHint")}
        </p>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

function ReplyOption({ bot }: { bot: BotProfile }) {
  return (
    <DropdownMenuRadioItem value={String(bot.id)}>
      <BotAvatar index={bot.avatar} />
      <span className="min-w-0 truncate">{bot.name}</span>
      <span className="ml-auto shrink-0 text-xs text-muted-foreground">
        {getAgentDisplayName(bot.agentType)}
      </span>
    </DropdownMenuRadioItem>
  )
}
