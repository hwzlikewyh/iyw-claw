"use client"

import { useEffect, useState } from "react"
import { Bot, MessagesSquare, Pencil, Plus, Search } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { BotAvatar } from "@/components/bot-groups/bot-avatar"
import { BotProfileDialog } from "@/components/bot-groups/bot-profile-dialog"
import {
  BotGroupEmptyRow,
  BotGroupSidebarRow,
} from "@/components/bot-groups/bot-group-sidebar"
import { useBotGroups } from "@/contexts/bot-groups-context"
import type { BotSidebarRow } from "@/components/conversations/sidebar-conversation-grouping"
import { useAcpAgents } from "@/hooks/use-acp-agents"
import { listBotProfiles, watchBotGroups } from "@/lib/bot-group-api"
import { getTransport } from "@/lib/transport"
import type { BotProfile } from "@/lib/types"
import { useTabStore } from "@/stores/tab-store"
import { useWorkbenchApps } from "./provider"
import { useGroupEntries } from "./group-shortcuts"

function useProfiles() {
  const [items, setItems] = useState<BotProfile[] | null>(null)
  const [attempt, retry] = useState(0)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    const transport = getTransport()
    let closed = false,
      revision = 0
    const reload = async () => {
      const request = ++revision
      const current = () =>
        !closed && request === revision && getTransport() === transport
      try {
        const list = await listBotProfiles()
        if (!current()) return
        setFailed(false)
        setItems(list)
      } catch {
        if (current()) setFailed(true)
      }
    }
    const stop = watchBotGroups("catalog", reload)
    return () => {
      closed = true
      stop()
    }
  }, [attempt])
  return {
    items,
    failed,
    reload: () => {
      setFailed(false)
      retry((n) => n + 1)
    },
  }
}

function useSelectedBot(bot: BotProfile) {
  const { preferences } = useWorkbenchApps()
  const binding = preferences.bindings[`bot:${bot.id}`]
  return useTabStore(
    (s) =>
      !!binding &&
      (binding.conversation
        ? s.rawTabs.some(
            (tab) =>
              tab.id === s.activeTabId &&
              tab.conversationId === binding.conversation
          )
        : binding.tab === s.activeTabId)
  )
}

function BotRow({ bot, edit }: { bot: BotProfile; edit: () => void }) {
  const t = useTranslations("WorkbenchApps")
  const { chat } = useWorkbenchApps()
  const selected = useSelectedBot(bot)
  return (
    <div
      className="group/bot flex items-center gap-1 rounded-xl pr-1 hover:bg-sidebar-accent data-[selected=true]:bg-primary/10"
      data-selected={selected}
    >
      <button
        type="button"
        aria-current={selected ? "page" : undefined}
        disabled={!bot.enabled}
        onClick={() => void chat(bot)}
        className="flex min-w-0 flex-1 items-center gap-2.5 rounded-lg px-2.5 py-2 text-left disabled:opacity-60"
      >
        <BotAvatar
          className="size-8 bg-background text-base"
          index={bot.avatar}
        />
        <span className="min-w-0 space-y-0.5">
          <span className="block truncate text-[13px] font-medium">
            {bot.name}
          </span>
          <span className="block truncate text-xs text-muted-foreground">
            {bot.enabled ? bot.description || t("direct") : t("disabled")}
          </span>
        </span>
      </button>
      <Button
        size="icon-xs"
        variant="ghost"
        className="text-muted-foreground group-focus-within/bot:opacity-100 group-hover/bot:opacity-100 md:opacity-0"
        onClick={edit}
        aria-label={t("editBot", { name: bot.name })}
      >
        <Pencil />
      </Button>
    </div>
  )
}

function BotList({ query }: { query: string }) {
  const t = useTranslations("WorkbenchApps")
  const { agents } = useAcpAgents()
  const { items, failed, reload } = useProfiles()
  const [profile, edit] = useState<BotProfile | null | undefined>()
  const rows = items?.filter((bot) =>
    (bot.name + " " + bot.description).toLocaleLowerCase().includes(query)
  )
  return (
    <>
      <Button className="mx-3 mb-3" onClick={() => edit(null)}>
        <Plus />
        {t("newBot")}
      </Button>
      <div className="min-h-0 flex-1 space-y-1 overflow-y-auto px-2">
        {failed ? (
          <Button size="sm" variant="ghost" onClick={reload}>
            {t("failed")}
          </Button>
        ) : rows?.length ? (
          rows.map((bot) => (
            <BotRow key={bot.id} bot={bot} edit={() => edit(bot)} />
          ))
        ) : (
          <p
            role="status"
            className="px-2 py-5 text-center text-xs text-muted-foreground"
          >
            {t(!items ? "loading" : query ? "noMatches" : "noBots")}
          </p>
        )}
      </div>
      {profile !== undefined && (
        <BotProfileDialog
          open
          profile={profile}
          agents={agents}
          onOpenChange={(open) => {
            if (!open) edit(undefined)
          }}
          onSaved={() => {
            edit(undefined)
            reload()
          }}
        />
      )}
    </>
  )
}

function GroupRows({ rows }: { rows: BotSidebarRow[] }) {
  const t = useTranslations("WorkbenchApps")
  const links = useGroupEntries()
  const sections = [false, true].map((linked) => ({
    label: t(linked ? "linkedGroups" : "myGroups"),
    visible: rows.filter((item) => links.has(item.groupId) === linked),
  }))
  return sections.map(({ label, visible }) =>
    visible.length ? (
      <section
        key={label}
        className="space-y-0.5 py-2 not-first:mt-2 not-first:border-t"
      >
        <h3 className="px-2 pb-1 text-xs font-medium text-muted-foreground">
          {label}
        </h3>
        {visible.map((row) => (
          <BotGroupSidebarRow
            key={`${row.groupId}:${row.topicId ?? ""}`}
            row={row}
          />
        ))}
      </section>
    ) : null
  )
}

function GroupList({ query }: { query: string }) {
  const links = useGroupEntries()
  const t = useTranslations("WorkbenchApps")
  const ctx = useBotGroups()
  const rows: BotSidebarRow[] = query
    ? ctx.groups.flatMap((g) => {
        const name = g.name + " " + (links.get(g.id)?.label ?? "")
        const groupMatch = name.toLocaleLowerCase().includes(query)
        const topics = g.topics.filter(
          (topic) =>
            groupMatch || topic.title.toLocaleLowerCase().includes(query)
        )
        if (!groupMatch && !topics.length) return []
        const group = {
          kind: "bot-group" as const,
          groupId: g.id,
          topicId: undefined as number | undefined,
        }
        return [
          group,
          ...topics.map((topic) => ({ ...group, topicId: topic.id })),
        ]
      })
    : ctx.rows
  return (
    <>
      <Button className="mx-3 mb-3" onClick={() => ctx.openDialog("create")}>
        <Plus />
        {t("newGroup")}
      </Button>
      <div className="min-h-0 flex-1 space-y-0.5 overflow-y-auto px-2">
        <GroupRows rows={rows} />
        {!rows.length &&
          (query ? (
            <p role="status" className="p-3 text-xs text-muted-foreground">
              {t("noMatches")}
            </p>
          ) : (
            <BotGroupEmptyRow />
          ))}
      </div>
    </>
  )
}

export function BotDirectory() {
  const { section, scope } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  const [query, setQuery] = useState("")
  const bots = section === "bots"
  const Icon = bots ? Bot : MessagesSquare
  const match = query.trim().toLocaleLowerCase()
  const label = t(bots ? "botFilter" : "groupFilter")
  if (bots && !scope)
    return (
      <p role="status" className="p-4 text-sm text-muted-foreground">
        {t("botAccount")}
      </p>
    )
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <h2 className="flex h-14 shrink-0 items-center gap-2 px-4 text-sm font-semibold">
        <Icon className="size-[18px]" />
        {t(bots ? "bots" : "groups")}
      </h2>
      <label className="relative mx-3 mb-2">
        <Search className="absolute top-2.5 left-2.5 size-3.5 text-muted-foreground" />
        <Input
          id={bots ? "workbench-bot-search" : undefined}
          type="search"
          value={query}
          aria-label={label}
          placeholder={label}
          onChange={(e) => setQuery(e.target.value)}
          className="h-9 bg-background pl-8 text-xs"
        />
      </label>
      {bots ? (
        <BotList key={scope} query={match} />
      ) : (
        <GroupList query={match} />
      )}
    </div>
  )
}
