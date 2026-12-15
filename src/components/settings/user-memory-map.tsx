"use client"

import { Relations } from "./user-memory-links"
import { useEffect, useState } from "react"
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
import {
  memoryGraph,
  type GraphNode,
  type GraphResult,
} from "@/lib/account-memory"
import type { UserMemoryDocumentId } from "@/lib/user-memory-documents"
import { toErrorMessage } from "@/lib/app-error"
import { CloudEntryAction } from "./user-memory-cloud"
import type { UserMemoryEntry } from "@/lib/user-memory-entries"
import type { MemoryRevisionEntry } from "@/lib/user-memory-authority"
import { MemoryHistoryButton } from "./user-memory-history"
import { conversationLink, useMemoryEvidence } from "./user-memory-evidence"

type Entry = UserMemoryEntry
const NODE_LIMIT = 3
const TRAIL_LIMIT = 12

type Selection = { document: UserMemoryDocumentId; id: string }
function useRelations(selected: Selection) {
  const [state, set] = useState<{
    id: string
    data?: GraphResult
    error?: string
  }>()
  const [attempt, retry] = useState(0)
  const { document, id } = selected
  useEffect(() => {
    let live = true
    memoryGraph(document, id)
      .then((data) => {
        if (live && data?.id === id) set({ id, data })
      })
      .catch((reason) => {
        if (live) set({ id, error: toErrorMessage(reason) })
      })
    return () => {
      live = false
    }
  }, [id, document, attempt])
  return {
    ...(state?.id === id ? state : undefined),
    retry: () => {
      set(undefined)
      retry((v) => v + 1)
    },
  }
}
export function MemoryMap({
  entries,
  document,
}: {
  entries: Entry[]
  document: UserMemoryDocumentId
}) {
  const t = useTranslations("UserMemorySettings.map")
  const scope = useTranslations("UserMemorySettings.overview")
  const status = useTranslations("UserMemorySettings.entries")
  const [trail, setTrail] = useState<Selection[]>([])
  const selected = trail[trail.length - 1] ?? { document, id: entries[0].id }
  const relation = useRelations(selected)
  const current =
    relation.data?.focus ?? entries.find((item) => item.id === selected.id)
  const select = (id: string) =>
    setTrail(id === entries[0].id ? [] : [{ id, document }])
  const follow = (node: GraphNode) =>
    setTrail((history) => [
      ...history.slice(1 - TRAIL_LIMIT),
      { document: node.document, id: node.id },
    ])
  const back = () => setTrail((history) => history.slice(0, -1))
  if (!current)
    return (
      <div role="status" className="text-sm">
        <Button variant="ghost" onClick={back}>
          {t("back")}
        </Button>
        {relation.error ?? status("loading")}
      </div>
    )
  return (
    <section aria-label={t("title")} className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
        <span>{t("hint")}</span>
        {trail.length > 0 && (
          <Button size="sm" variant="ghost" onClick={back}>
            {t("back")}
          </Button>
        )}
      </div>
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
            <Network className="size-4 shrink-0 text-primary" />
            {t(selected.document)} ·{" "}
            {scope(current.scopeType === "global" ? "global" : "workspace")} ·{" "}
            {status(current.active ? "active" : "inactive")}
          </p>
          <p className="max-h-40 overflow-auto whitespace-pre-wrap text-sm font-medium leading-6 [overflow-wrap:anywhere]">
            {current.content}
          </p>
          <CloudEntryAction entry={current} disabled={false} />
          {!current.cloudOnly && (
            <MemoryHistoryButton
              key={current.id}
              id={current.id}
              content={current.content}
              label={t("more")}
            />
          )}
        </div>
        <Connector />
        <div className="min-w-0 space-y-3">
          <Relations state={relation} onSelect={follow} />
          {!current.cloudOnly && (
            <EvidenceNodes
              current={current}
              entries={entries}
              select={select}
              hasLinks={!!relation.data?.nodes.length}
            />
          )}
        </div>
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
  hasLinks,
  current,
  entries,
  select,
}: {
  current: Entry
  hasLinks: boolean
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
      {!hasLinks && related.length > 0 && (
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
