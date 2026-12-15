"use client"

import {
  Bot,
  ChevronRight,
  Ellipsis,
  Hash,
  Plus,
  Trash2,
  UsersRound,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { useBotGroups } from "@/contexts/bot-groups-context"
import type { BotSidebarRow } from "@/components/conversations/sidebar-conversation-grouping"
import { cn } from "@/lib/utils"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import type { BotDeleteSelection } from "./bot-delete-dialog"

export function BotGroupEmptyRow() {
  const t = useTranslations("BotGroups")
  const { error, loading, reload, openDialog } = useBotGroups()
  return (
    <button
      type="button"
      disabled={loading}
      title={error ?? undefined}
      className="flex h-8 w-full items-center gap-2 rounded-lg px-2 text-xs text-muted-foreground hover:bg-sidebar-accent/60 hover:text-sidebar-foreground disabled:cursor-wait"
      onClick={() => (error ? void reload() : openDialog("create"))}
    >
      {!loading && !error && <Plus className="size-3.5" aria-hidden />}
      {loading ? t("loading") : error ? t("retryGroups") : t("newGroup")}
    </button>
  )
}

export function BotGroupActions({ className }: { className: string }) {
  const t = useTranslations("BotGroups")
  const { openDialog } = useBotGroups()
  return (
    <div className="absolute top-1/2 right-1.5 flex -translate-y-1/2 items-center gap-px">
      <button
        type="button"
        title={t("manageBots")}
        aria-label={t("manageBots")}
        onClick={() => openDialog("manageBots")}
        className={className}
      >
        <Bot className="size-3.5" />
      </button>
      <button
        type="button"
        title={t("newGroup")}
        aria-label={t("newGroup")}
        onClick={() => openDialog("create")}
        className={className}
      >
        <Plus className="size-3.5" />
      </button>
    </div>
  )
}

function ItemMenu({ target }: { target: BotDeleteSelection }) {
  const t = useTranslations("BotGroups")
  const { requestDelete } = useBotGroups()
  return (
    <DropdownMenu>
      <DropdownMenuTrigger
        aria-label={t("moreFor", { name: target.name })}
        className="grid size-6 shrink-0 place-content-center rounded-md text-muted-foreground opacity-0 hover:bg-sidebar-accent hover:text-foreground group-hover/bot:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100 [@media(hover:none)]:opacity-100"
      >
        <Ellipsis className="size-3.5" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        <DropdownMenuItem
          variant="destructive"
          onSelect={() => requestDelete(target)}
        >
          <Trash2 className="size-3.5" />
          {t(target.kind === "group" ? "deleteGroup" : "deleteTopic")}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

export function BotGroupSidebarRow({ row }: { row: BotSidebarRow }) {
  const ctx = useBotGroups()
  const t = useTranslations("BotGroups")
  const group = ctx.groups.find((item) => item.id === row.groupId)
  if (!group) return null
  const expanded = !ctx.collapsed.has(group.id)
  const selected = ctx.active && ctx.group?.id === group.id
  if (row.topicId !== undefined) {
    const topic = group.topics.find((item) => item.id === row.topicId)
    if (!topic) return null
    const current = selected && ctx.topic?.id === topic.id
    return (
      <div className="group/bot flex h-8 min-w-0 items-center rounded-lg pr-1 hover:bg-sidebar-accent/60">
        <button
          type="button"
          title={topic.title}
          aria-current={current ? "page" : undefined}
          onClick={() => ctx.open(group, topic.id)}
          className={cn(
            "relative flex h-8 min-w-0 flex-1 items-center gap-2 rounded-lg pr-2 pl-7 text-left text-[0.8125rem]",
            "before:absolute before:inset-y-0 before:left-3.5 before:w-px before:bg-sidebar-border",
            "hover:bg-sidebar-accent/60 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset",
            current &&
              "bg-sidebar-accent font-medium text-sidebar-accent-foreground"
          )}
        >
          <Hash
            className="size-3.5 shrink-0 text-muted-foreground"
            aria-hidden
          />
          <span className="truncate">{topic.title}</span>
        </button>
        <ItemMenu
          target={{
            kind: "topic",
            id: topic.id,
            groupId: group.id,
            name: topic.title,
          }}
        />
      </div>
    )
  }
  return (
    <div
      className={cn(
        "group/bot flex h-8 items-center rounded-lg pr-1 hover:bg-sidebar-accent/60",
        selected && !expanded && "bg-sidebar-accent"
      )}
    >
      <button
        type="button"
        onClick={() => ctx.toggleGroup(group.id)}
        aria-label={group.name}
        aria-expanded={expanded}
        className="grid size-7 shrink-0 place-content-center rounded-md text-muted-foreground hover:text-foreground"
      >
        <ChevronRight
          className={cn("size-3 transition-transform", expanded && "rotate-90")}
        />
      </button>
      <button
        type="button"
        onClick={() =>
          ctx.open(
            group,
            ctx.group?.id === group.id ? ctx.topic?.id : undefined
          )
        }
        title={group.name}
        className="flex h-full min-w-0 flex-1 items-center gap-2 rounded-md text-left text-[0.8125rem] font-medium"
      >
        <UsersRound
          className="size-3.5 shrink-0 text-muted-foreground"
          aria-hidden
        />
        <span className="truncate">{group.name}</span>
      </button>
      <button
        type="button"
        title={t("newTopic")}
        aria-label={t("newTopic")}
        onClick={() => ctx.createTopic(group)}
        className="grid size-6 shrink-0 place-content-center rounded-md text-muted-foreground opacity-0 hover:text-foreground group-hover/bot:opacity-100 focus-visible:opacity-100 [@media(hover:none)]:opacity-100"
      >
        <Plus className="size-3.5" />
      </button>
      <ItemMenu target={{ kind: "group", id: group.id, name: group.name }} />
    </div>
  )
}
