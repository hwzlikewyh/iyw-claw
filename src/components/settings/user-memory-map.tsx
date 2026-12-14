"use client"

import { useState } from "react"
import {
  ArrowUpRight,
  BookOpen,
  History,
  MessageSquare,
  Network,
  ThumbsUp,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import type { UserMemoryEntry } from "@/lib/user-memory-entries"
import type { MemoryRevisionEntry } from "@/lib/user-memory-authority"
import { MemoryHistoryButton } from "./user-memory-history"
import { conversationLink, useMemoryEvidence } from "./user-memory-evidence"

type Entry = UserMemoryEntry
const NODE_LIMIT = 3

export function MemoryMap({ entries }: { entries: Entry[] }) {
  const t = useTranslations("UserMemorySettings.map")
  const scope = useTranslations("UserMemorySettings.overview")
  const status = useTranslations("UserMemorySettings.entries")
  const [selected, select] = useState<string>()
  const current = entries.find((item) => item.id === selected) ?? entries[0]
  if (!current) return null
  return (
    <section aria-label={t("title")} className="space-y-3">
      <p className="text-xs text-muted-foreground">{t("hint")}</p>
      <div className="grid items-center gap-y-3 rounded-lg border bg-muted/20 p-3 lg:grid-cols-[minmax(0,1fr)_5%_minmax(0,1fr)_5%_minmax(0,1fr)] lg:p-5">
        <ul className="max-h-36 min-w-0 space-y-1 overflow-y-auto lg:max-h-80">
          {entries.map((entry) => (
            <li key={entry.id}>
              <button
                type="button"
                className="flex w-full items-center gap-2 rounded-md border border-transparent p-2 text-left text-sm hover:bg-muted aria-pressed:border-primary/30 aria-pressed:bg-background aria-pressed:text-primary"
                onClick={() => select(entry.id)}
                aria-pressed={entry.id === current.id}
              >
                <span
                  className={
                    entry.id === current.id
                      ? "size-2 shrink-0 rounded-full bg-primary"
                      : "size-2 shrink-0 rounded-full border border-muted-foreground/60"
                  }
                />
                <span className="line-clamp-2 [overflow-wrap:anywhere]">
                  {entry.content}
                </span>
              </button>
            </li>
          ))}
        </ul>
        <Connector />
        <div
          className="min-w-0 space-y-3 rounded-lg border border-primary/40 bg-background p-4"
          aria-live="polite"
        >
          <p className="flex items-center gap-2 text-xs text-muted-foreground">
            <Network className="size-4 text-primary" />
            {scope(
              current.scopeType === "global" ? "global" : "workspace"
            )} · {status(current.active ? "active" : "inactive")}
          </p>
          <p className="max-h-40 overflow-auto whitespace-pre-wrap text-sm font-medium leading-6 [overflow-wrap:anywhere]">
            {current.content}
          </p>
          <MemoryHistoryButton
            key={current.id}
            id={current.id}
            content={current.content}
            label={t("more")}
          />
        </div>
        <Connector />
        <EvidenceNodes current={current} entries={entries} select={select} />
      </div>
      <p className="text-xs text-muted-foreground">{t("bot")}</p>
    </section>
  )
}

function Connector() {
  return (
    <div
      aria-hidden
      className="mx-auto -my-3 h-6 w-px bg-primary/40 lg:my-0 lg:h-px lg:w-full"
    />
  )
}

function EvidenceNodes({
  current,
  entries,
  select,
}: {
  current: Entry
  entries: Entry[]
  select: (id: string) => void
}) {
  const t = useTranslations("UserMemorySettings.map")
  const status = useTranslations("UserMemorySettings.entries")
  const { data, error, retry } = useMemoryEvidence(current.id)
  if (error)
    return (
      <p
        role="alert"
        className="text-xs text-destructive [overflow-wrap:anywhere]"
      >
        {error}
        <Button onClick={retry} variant="ghost">
          {t("retry")}
        </Button>
      </p>
    )
  if (!data)
    return (
      <p role="status" className="text-xs">
        {status("loading")}
      </p>
    )
  const latest = data.history[0]
  const targets = new Set(latest?.item.relations?.map((r) => r.target_id))
  const sources = new Set(current.sources.filter(Boolean))
  const related = entries.filter(
    (entry) =>
      entry.id !== current.id &&
      (targets.has(entry.id) ||
        entry.sources.some((source) => sources.has(source)))
  )
  const used = data.receipts.filter((item) => item.feedback === "used").length
  const reviewed = data.receipts.filter((item) => item.feedback).length
  return (
    <div
      className="min-w-0 space-y-3 border-l border-primary/30 pl-3 text-xs"
      aria-live="polite"
    >
      <SourceNode revision={latest} count={sources.size} />
      {related.length > 0 && (
        <div className="space-y-1 rounded-md border bg-background p-3">
          {related.slice(0, NODE_LIMIT).map((item) => (
            <button
              type="button"
              key={item.id}
              className="flex w-full items-center gap-2 text-left hover:underline"
              onClick={() => select(item.id)}
            >
              <span className="shrink-0 text-muted-foreground">
                {t(targets.has(item.id) ? "relation" : "shared")}
              </span>
              <span className="truncate">{item.content}</span>
              <ArrowUpRight className="size-3 shrink-0" />
            </button>
          ))}
        </div>
      )}
      <div className="space-y-2 rounded-md border bg-background p-3">
        <p className="flex items-center gap-2">
          <History className="size-4 text-muted-foreground" />
          {t("deliveries", { count: data.receipts.length })}
        </p>
        <p className="flex items-center gap-2">
          <ThumbsUp className="size-4 text-muted-foreground" />
          {reviewed ? t("reviews", { used, reviewed }) : t("unknown")}
        </p>
      </div>
    </div>
  )
}

function SourceNode({
  revision,
  count,
}: {
  revision?: MemoryRevisionEntry
  count: number
}) {
  const t = useTranslations("UserMemorySettings.map")
  const chats = new Map(
    (revision?.sources ?? []).flatMap((source) =>
      source.availability === "available" && source.conversation
        ? [[source.conversation.id, source.conversation] as const]
        : []
    )
  )
  return (
    <div className="space-y-2 rounded-md border bg-background p-3">
      <p className="flex items-center gap-2 text-muted-foreground">
        <BookOpen className="size-4" />
        {t("sources", { count })}
      </p>
      {Array.from(chats.values())
        .slice(0, NODE_LIMIT)
        .map((chat) => (
          <a
            key={chat.id}
            href={conversationLink(chat)}
            className="flex items-center gap-1.5 hover:underline"
          >
            <MessageSquare className="size-3 shrink-0" />
            <span className="truncate">{chat.title || chat.agentType}</span>
            <ArrowUpRight className="size-3 shrink-0" />
          </a>
        ))}
      {!chats.size && <p>{t("noChat")}</p>}
    </div>
  )
}
