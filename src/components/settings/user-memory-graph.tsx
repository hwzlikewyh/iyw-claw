"use client"
import { useTranslations } from "next-intl"
import type {
  MemoryRevisionEntry,
  MemoryRecallReceipt,
} from "@/lib/user-memory-authority"

export function MemoryGraph({
  history,
  receipts,
}: {
  history: MemoryRevisionEntry[]
  receipts: MemoryRecallReceipt[]
}) {
  const t = useTranslations("UserMemorySettings.overview")
  const sources = new Set(
    history.flatMap((item) =>
      item.sources
        .filter(
          (source) => source.availability === "available" && source.conversation
        )
        .map((source) => source.conversation!.id)
    )
  )
  const used = receipts.filter((item) => item.feedback === "used").length
  if (!history.length && !receipts.length) return null
  const nodes = [
    { label: t("sources"), value: sources.size, target: "versions" },
    { label: t("versions"), value: history.length, target: "versions" },
    { label: t("receipts"), value: receipts.length, target: "receipts" },
    { label: t("helpful"), value: used, target: "receipts" },
  ]
  return (
    <section
      aria-label={t("graph")}
      className="rounded-lg border bg-muted/20 p-3"
    >
      <h3 className="text-sm font-medium">{t("graph")}</h3>
      <ol className="mt-3 flex items-center">
        {nodes.map(({ label, value, target }, index) => (
          <li key={label} className="flex min-w-0 flex-1 items-center">
            {index > 0 && (
              <span aria-hidden className="h-px w-3 shrink-0 bg-border" />
            )}
            <button
              type="button"
              className="flex min-w-0 flex-1 flex-col items-center gap-1 rounded-md p-1 text-xs enabled:hover:bg-accent"
              disabled={!value}
              onClick={(event) =>
                event.currentTarget
                  .closest("section")
                  ?.parentElement?.querySelector(
                    '[data-memory-section="' + target + '"]'
                  )
                  ?.scrollIntoView({ block: "nearest" })
              }
            >
              <span className="grid size-9 place-items-center rounded-full border border-primary/30 bg-background font-medium tabular-nums text-primary">
                {value}
              </span>
              <span className="break-words">{label}</span>
            </button>
          </li>
        ))}
      </ol>
      <p className="mt-2 text-xs text-muted-foreground">{t("graphHint")}</p>
    </section>
  )
}
