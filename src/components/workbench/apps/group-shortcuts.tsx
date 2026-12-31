"use client"

import { ArrowUpRight, Link2, Send } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { BotAvatar } from "@/components/bot-groups/bot-avatar"
import { BotGroupEmptyTopic } from "@/components/bot-groups/bot-group-chat-view"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { enabledGroupBots, groupMention } from "@/lib/bot-group-mentions"
import type { BotGroup } from "@/lib/types"
import type { AppEntry } from "./entries"
import { updatePreferences } from "./preferences"
import { useOptionalApps } from "./provider"
import { EntryIcon } from "./rail"

type Insert = (content: ReturnType<typeof groupMention>) => void
type Props = { group: BotGroup; insert: Insert }

export function useGroupEntries() {
  const apps = useOptionalApps()
  const links = new Map<number, AppEntry>()
  if (!apps?.scope || !apps.catalog.allowed) return links
  for (const [key, id] of Object.entries(apps.preferences.groupEntries)) {
    const entry = apps.entries.get(id)
    if (entry && (entry.mode === "single" || entry.project))
      links.set(Number(key), entry)
  }
  return links
}

function LinkPicker({ group }: { group: BotGroup }) {
  const apps = useOptionalApps()
  const { groups } = useBotGroups()
  const t = useTranslations("WorkbenchApps")
  const links = useGroupEntries()
  if (!apps?.scope || !apps.catalog.allowed) return null
  const entry = links.get(group.id)
  const other = new Set(
    groups.filter((g) => g.id !== group.id).map((g) => links.get(g.id)?.id)
  )
  const choices = [...apps.entries.values()].filter(
    (item) => (item.mode === "single" || item.project) && !other.has(item.id)
  )
  if (!choices.length) return null
  function change(id: string) {
    if (!apps || (id && !choices.some((item) => item.id === id))) return
    updatePreferences(apps.scope, (draft) => {
      if (id) draft.groupEntries[group.id] = id
      else delete draft.groupEntries[group.id]
    })
  }
  return (
    <label
      className="relative inline-flex h-7 shrink-0 items-center gap-1 rounded-md px-2 text-muted-foreground hover:bg-muted focus-within:ring-2 focus-within:ring-ring"
      title={t("groupShortcut")}
    >
      <Link2 className="size-3.5" aria-hidden />
      {!entry && t("linkGroup")}
      <select
        value={entry?.id ?? ""}
        aria-label={t("linkGroup")}
        className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
        onChange={(e) => change(e.target.value)}
      >
        <option value="">{t(entry ? "unlinkGroup" : "linkGroup")}</option>
        {choices.map((item) => (
          <option value={item.id} key={item.id}>
            {item.label}
            {item.project ? ` · ${item.app.label}` : ""}
          </option>
        ))}
      </select>
    </label>
  )
}

// 仅在用户点选时把可见名称插入当前草稿。名称里的 @ 不应改变本条消息的收件人。
function LinkedApp({ entry, insert }: { entry: AppEntry; insert: Insert }) {
  const apps = useOptionalApps()
  const t = useTranslations("WorkbenchApps")
  const title = entry.label
    .replace(/[\p{Cc}\p{Cf}]/gu, " ")
    .replace(/@/gu, "＠")
  return (
    <>
      <Button
        size="sm"
        variant="ghost"
        className="h-7 max-w-44 gap-1 bg-primary/5 px-2 text-xs text-primary"
        title={t("openLinked", { name: entry.label })}
        onClick={() => void apps?.openEntry(entry)}
      >
        <EntryIcon compact entry={entry} />
        <span className="truncate">{entry.label}</span>
        <ArrowUpRight className="size-3" />
      </Button>
      <Button
        variant="ghost"
        size="sm"
        className="h-7 px-2 text-xs"
        title={t("groupShortcut")}
        onClick={() => insert({ text: `「${title}」 `, append: true })}
      >
        {t("insertName")}
      </Button>
    </>
  )
}

export function GroupShortcuts({ group, insert }: Props) {
  const t = useTranslations("WorkbenchApps")
  const entry = useGroupEntries().get(group.id)
  const bots = enabledGroupBots(group)
  return (
    <div className="flex min-w-0 flex-wrap items-center gap-1 px-5 text-xs">
      <div className="flex min-w-28 flex-1 gap-1 overflow-x-auto [scrollbar-width:thin]">
        {bots.map((bot) => (
          <button
            type="button"
            key={bot.id}
            title={t("mention", { name: bot.name })}
            onClick={() => insert(groupMention(bot.name))}
            className="h-7 max-w-44 shrink-0 truncate rounded-md bg-muted px-2 text-muted-foreground hover:bg-accent hover:text-foreground"
          >
            @{bot.name}
          </button>
        ))}
      </div>
      <div className="flex max-w-full items-center">
        {entry && <LinkedApp entry={entry} insert={insert} />}
        <LinkPicker group={group} />
      </div>
    </div>
  )
}

export function GroupWelcome({ group, insert }: Props) {
  const t = useTranslations("WorkbenchApps")
  const bots = enabledGroupBots(group)
  const entry = useGroupEntries().get(group.id)
  if (!bots.length) return <BotGroupEmptyTopic />
  return (
    <div className="mx-auto grid w-full max-w-3xl gap-2.5 px-5 py-4 lg:py-12">
      <div className="relative mb-1 overflow-hidden rounded-2xl bg-primary/[0.07] px-6 py-8 sm:py-10 sm:pr-48">
        <div className="absolute -right-1 -bottom-6 hidden size-44 items-center justify-center rounded-full bg-primary/[0.06] sm:flex">
          <Send
            aria-hidden
            className="size-24 rotate-12 fill-primary/10 text-primary/80"
            strokeWidth={1.35}
          />
        </div>
        <h2 className="truncate text-xl font-semibold" title={entry?.label}>
          {entry ? t("linkedIntro", { name: entry.label }) : t("topicIntro")}
        </h2>
        <p className="mt-2 text-[13px] text-muted-foreground">
          {t("chooseMember")}
        </p>
      </div>
      {bots.map((bot) => (
        <button
          key={bot.id}
          type="button"
          onClick={() => insert(groupMention(bot.name))}
          className="group flex min-w-0 items-center gap-3 rounded-2xl border bg-background px-4 py-3 text-left hover:border-primary/40 hover:bg-primary/[0.03]"
        >
          <BotAvatar index={bot.avatar} className="size-10 bg-muted text-xl" />
          <span className="min-w-0 grow text-[13px]">
            <b className="block truncate">{bot.name}</b>
            <span className="mt-1 block truncate text-muted-foreground">
              {bot.description || t("mention", { name: bot.name })}
            </span>
          </span>
          <ArrowUpRight
            className="size-5 shrink-0 text-muted-foreground/60 group-hover:text-primary"
            aria-hidden
          />
        </button>
      ))}
    </div>
  )
}
