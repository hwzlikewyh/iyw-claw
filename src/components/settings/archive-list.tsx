"use client"
import { useTranslations } from "next-intl"
import { useEffect, useState } from "react"
import { formatConversationTitle } from "@/lib/conversation-title"
import type { DbConversationSummary, MessageTurn } from "@/lib/types"
import {
  conversationTurnText,
  loadConversationMenuHistory,
} from "@/components/conversations/conversation-menu-data"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Dialog, DialogContent, DialogTitle } from "@/components/ui/dialog"
type ListProps = {
  rows: DbConversationSummary[]
  busy: boolean
  preview: (row: DbConversationSummary) => void
  restore: (ids: number[]) => void
}
export function ArchiveList({ rows, busy, preview, restore }: ListProps) {
  const t = useTranslations("ConversationArchive")
  const [query, setQuery] = useState("")
  const [selected, setSelected] = useState<number[]>([])
  const visible = rows.filter((r) =>
    [formatConversationTitle(r.title), r.agent_type]
      .join(" ")
      .toLowerCase()
      .includes(query.trim().toLowerCase())
  )
  const ids = visible.filter((r) => selected.includes(r.id)).map((r) => r.id)

  return (
    <div className="space-y-3">
      <Input
        type="search"
        value={query}
        aria-label={t("search")}
        placeholder={t("search")}
        onChange={(e) => {
          setQuery(e.target.value)
          setSelected([])
        }}
      />
      <Selection
        visible={visible}
        busy={busy}
        ids={ids}
        setSelected={setSelected}
        restore={restore}
      />
      {!visible.length && (
        <p className="py-10 text-center text-sm text-muted-foreground">
          {t(query ? "noMatch" : "empty")}
        </p>
      )}
      <div className="divide-y">
        {visible.map((row) => {
          return (
            <ArchiveRow
              key={row.id}
              row={row}
              busy={busy}
              preview={preview}
              restore={restore}
              selected={selected.includes(row.id)}
              toggle={(checked) =>
                setSelected(
                  checked ? [...ids, row.id] : ids.filter((id) => id !== row.id)
                )
              }
            />
          )
        })}
      </div>
    </div>
  )
}

function ArchiveRow({
  row,
  busy,
  preview,
  restore,
  selected,
  toggle,
}: Omit<ListProps, "rows"> & {
  row: DbConversationSummary
  selected: boolean
  toggle: (checked: boolean) => void
}) {
  const t = useTranslations("ConversationArchive")
  const title = formatConversationTitle(row.title) || t("untitled")
  return (
    <div key={row.id} className="flex items-center gap-3 py-3 text-sm">
      <input
        type="checkbox"
        aria-label={title}
        disabled={busy}
        checked={selected}
        onChange={(e) => toggle(e.target.checked)}
      />
      <button
        className="min-w-0 flex-1 text-left hover:underline"
        onClick={() => preview(row)}
      >
        <span className="block truncate font-medium">{title}</span>
        <span className="text-xs text-muted-foreground">
          {row.agent_type} · {t("updated")}{" "}
          {new Date(row.updated_at).toLocaleDateString()}
        </span>
      </button>
      <Button
        variant="outline"
        size="sm"
        disabled={busy}
        onClick={() => restore([row.id])}
      >
        {t("restore")}
      </Button>
    </div>
  )
}
function useHistory(row: DbConversationSummary) {
  const [turns, setTurns] = useState<MessageTurn[] | null>(null)
  const [failed, setFailed] = useState(false)
  useEffect(() => {
    const controller = new AbortController()
    void loadConversationMenuHistory(row.id, controller.signal)
      .then((result) => {
        if (!controller.signal.aborted) setTurns(result.turns)
      })
      .catch(() => {
        if (!controller.signal.aborted) setFailed(true)
      })
    return () => controller.abort()
  }, [row.id])
  return { turns, failed }
}
export function History({
  row,
  close,
  restore,
  busy,
}: {
  row: DbConversationSummary
  close: () => void
  restore: () => void
  busy: boolean
}) {
  const t = useTranslations("ConversationArchive")
  const { turns, failed } = useHistory(row)
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) close()
      }}
    >
      <DialogContent className="sm:max-w-2xl">
        <DialogTitle className="truncate pr-6">
          {formatConversationTitle(row.title) || t("untitled")}
        </DialogTitle>
        <HistoryBody turns={turns} failed={failed} agent={row.agent_type} />
        <div className="flex justify-end gap-2">
          <Button variant="outline" onClick={close}>
            {t("back")}
          </Button>
          <Button disabled={busy} onClick={restore}>
            {t("restore")}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  )
}

function Selection({
  visible,
  busy,
  ids,
  setSelected,
  restore,
}: Pick<ListProps, "busy" | "restore"> & {
  visible: DbConversationSummary[]
  ids: number[]
  setSelected: (ids: number[]) => void
}) {
  const t = useTranslations("ConversationArchive")
  const all = visible.length > 0 && ids.length === visible.length
  return (
    <div className="flex items-center justify-between gap-3 text-sm">
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          checked={all}
          disabled={!visible.length || busy}
          onChange={() => setSelected(all ? [] : visible.map((r) => r.id))}
        />
        {t("select", { count: visible.length })}
      </label>
      <Button
        size="sm"
        disabled={busy || !ids.length}
        onClick={() => restore(ids)}
      >
        {t("batch", { count: ids.length })}
      </Button>
    </div>
  )
}
function HistoryBody({
  turns,
  failed,
  agent,
}: {
  turns: MessageTurn[] | null
  failed: boolean
  agent: string
}) {
  const t = useTranslations("ConversationArchive")
  return (
    <div className="max-h-[55vh] space-y-4 overflow-auto text-sm">
      {failed
        ? t("failed")
        : turns === null
          ? t("loading")
          : !turns.length
            ? t("noHistory")
            : turns.map((turn, i) => (
                <div key={i}>
                  <b>
                    {turn.role === "user"
                      ? t("you")
                      : turn.role === "assistant"
                        ? agent
                        : t("system")}
                  </b>
                  <p className="mt-1 whitespace-pre-wrap break-words">
                    {conversationTurnText(turn) || t("nonText")}
                  </p>
                </div>
              ))}
    </div>
  )
}
