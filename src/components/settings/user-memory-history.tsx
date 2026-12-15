"use client"

import { MemoryGraph } from "./user-memory-graph"
import {
  MemoryFeedbackContext,
  useMemoryEvidence,
  conversationLink,
} from "./user-memory-evidence"
import { useContext, useState } from "react"
import { ExternalLink, History, Loader2 } from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { toErrorMessage } from "@/lib/app-error"
import {
  recordMemoryRecallFeedback,
  type MemoryRevisionEntry,
  type MemoryRecallReceipt,
} from "@/lib/user-memory-authority"

export function MemoryHistoryButton({
  id,
  content,
  label,
}: {
  id: string
  content: string
  label?: string
}) {
  const { reload } = useContext(MemoryFeedbackContext)
  const [retired, setRetired] = useState(false)
  const t = useTranslations("UserMemorySettings.authority")
  const [open, setOpen] = useState(false)
  return (
    <>
      <Button
        variant="ghost"
        size={label ? "sm" : "icon"}
        title={t("history")}
        aria-label={label || t("history")}
        onClick={() => setOpen(true)}
      >
        <History className="size-4" />
        {label}
      </Button>
      <Dialog
        open={open}
        onOpenChange={(value) => {
          setOpen(value)
          if (!value && retired) reload()
        }}
      >
        <DialogContent className="max-h-[85vh] min-w-0 overflow-y-auto [overflow-wrap:anywhere] sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>{t("history")}</DialogTitle>
            <DialogDescription className="line-clamp-3 text-sm [overflow-wrap:anywhere]">
              {content}
            </DialogDescription>
          </DialogHeader>
          {open && (
            <HistoryContent
              id={id}
              onRetired={() => setRetired(true)}
              onClose={() => setOpen(false)}
            />
          )}
        </DialogContent>
      </Dialog>
    </>
  )
}

function HistoryContent({
  id,
  onClose,
  onRetired,
}: {
  id: string
  onClose: () => void
  onRetired: () => void
}) {
  const t = useTranslations("UserMemorySettings.authority")
  const map = useTranslations("UserMemorySettings.map")
  const { refresh } = useContext(MemoryFeedbackContext)
  const { data, error, retry } = useMemoryEvidence(id)
  if (error)
    return (
      <p role="alert" className="break-words text-sm text-destructive">
        {error}
        <Button onClick={retry} variant="ghost">
          {map("retry")}
        </Button>
      </p>
    )
  if (!data)
    return (
      <p role="status" className="flex gap-2 text-sm">
        <Loader2 className="size-4 animate-spin" />
        {t("loading")}
      </p>
    )
  return (
    <HistoryResult
      data={data}
      onClose={onClose}
      onFeedback={(retired) => {
        if (retired) onRetired()
        refresh()
      }}
    />
  )
}

function HistoryResult({
  data,
  onClose,
  onFeedback,
}: {
  data: { history: MemoryRevisionEntry[]; receipts: MemoryRecallReceipt[] }
  onClose: () => void
  onFeedback: (retired: boolean) => void
}) {
  const actions = useTranslations("UserMemorySettings.map")
  const t = useTranslations("UserMemorySettings.authority")
  return (
    <div className="min-w-0 space-y-4">
      <MemoryGraph {...data} />
      {data.history.length === 0 && (
        <p className="text-sm text-muted-foreground">{t("noHistory")}</p>
      )}
      <ol data-memory-section="versions" className="divide-y">
        {data.history.map((revision) => (
          <RevisionRow
            key={revision.revision}
            entry={revision}
            onClose={onClose}
          />
        ))}
      </ol>
      <h3 className="text-sm font-medium">{t("receipts")}</h3>
      {data.receipts.length === 0 ? (
        <p className="text-xs text-muted-foreground">{t("noReceipts")}</p>
      ) : (
        <ul
          data-memory-section="receipts"
          className="space-y-2 text-xs text-muted-foreground"
        >
          {data.receipts.map((receipt) => (
            <li key={receipt.id} className="break-words">
              {new Date(receipt.recordedAt).toLocaleString()} ·{" "}
              {receipt.feedback ? actions(receipt.feedback) : t("delivered")} ·
              v{receipt.items.map((item) => item.revision).join(", ")}
              {receipt.turnNonce !== null &&
                ` · ${t("turn")} ${receipt.turnNonce}`}
              <ReceiptFeedback receipt={receipt} onUpdated={onFeedback} />
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

function ReceiptFeedback({
  receipt,
  onUpdated,
}: {
  receipt: MemoryRecallReceipt
  onUpdated: (retired: boolean) => void
}) {
  const t = useTranslations("UserMemorySettings.authority")
  const [busy, setBusy] = useState(false)
  const actions = useTranslations("UserMemorySettings.map")
  const recordId = receipt.items[0]?.recordId
  const apply = async (verdict: "used" | "irrelevant" | "outdated") => {
    if (!recordId || busy) return
    setBusy(true)
    try {
      await recordMemoryRecallFeedback({
        receiptId: receipt.id,
        recordId,
        verdict,
      })
      onUpdated(verdict === "outdated")
    } catch (reason) {
      toast.error(toErrorMessage(reason))
    } finally {
      setBusy(false)
    }
  }
  return (
    <span className="mt-1 flex flex-wrap gap-1">
      {(["used", "irrelevant", "outdated"] as const).map((verdict) => (
        <Button
          key={verdict}
          size="sm"
          aria-pressed={receipt.feedback === verdict}
          variant={receipt.feedback === verdict ? "secondary" : "ghost"}
          title={t(verdict)}
          aria-label={t(verdict)}
          disabled={busy || !recordId}
          onClick={() => void apply(verdict)}
        >
          {actions(verdict)}
        </Button>
      ))}
    </span>
  )
}

function RevisionRow({
  entry,
  onClose,
}: {
  entry: MemoryRevisionEntry
  onClose: () => void
}) {
  const t = useTranslations("UserMemorySettings.authority")
  return (
    <li className="space-y-2 py-3">
      <div className="flex flex-wrap gap-2 text-xs text-muted-foreground">
        <span>v{entry.revision}</span>
        <span>{new Date(entry.recordedAt).toLocaleString()}</span>
        <span>
          {t.has(entry.state as "active")
            ? t(entry.state as "active")
            : entry.state}
        </span>
      </div>
      <p className="whitespace-pre-wrap break-words text-sm">
        {entry.item.redacted ? t("redacted") : entry.item.item?.content}
      </p>
      {entry.item.item?.valid_to && (
        <p className="text-xs text-muted-foreground">
          {t("validTo")}: {new Date(entry.item.item.valid_to).toLocaleString()}
        </p>
      )}
      {entry.item.relations?.map((relation) => (
        <p
          key={`${relation.relation}:${relation.target_id}`}
          className="break-all font-mono text-xs text-muted-foreground"
        >
          {relation.relation}: {relation.target_id}
        </p>
      ))}
      <HistorySources sources={entry.sources} onClose={onClose} />
    </li>
  )
}

function HistorySources({
  sources,
  onClose,
}: {
  sources: MemoryRevisionEntry["sources"]
  onClose: () => void
}) {
  const t = useTranslations("UserMemorySettings.authority")
  return (
    <ul className="space-y-1">
      {sources.map((source, index) => (
        <li
          key={`${source.sourceId}:${index}`}
          className="break-all text-xs text-muted-foreground"
        >
          {source.conversation ? (
            <Button
              variant="link"
              className="h-auto max-w-full justify-start whitespace-normal p-0 text-xs"
              onClick={() => {
                if (!source.conversation) return
                window.location.assign(conversationLink(source.conversation))
                onClose()
              }}
            >
              <ExternalLink className="size-3 shrink-0" />
              {source.conversation.title || t("sourceConversation")} ·{" "}
              {t("turn")} {source.turnNonce}
            </Button>
          ) : (
            <span className="font-mono">
              {source.sourceId}
              {source.availability === "deleted_or_missing" && (
                <span className="ml-2 font-sans">{t("sourceUnavailable")}</span>
              )}
            </span>
          )}
        </li>
      ))}
    </ul>
  )
}
