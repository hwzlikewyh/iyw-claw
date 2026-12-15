"use client"
import { useTranslations } from "next-intl"
import { ArrowUpRight, Cloud } from "lucide-react"
import { Button } from "@/components/ui/button"
import type { GraphResult, GraphNode } from "@/lib/account-memory"

interface Props {
  state: { data?: GraphResult; error?: string; retry: () => void }
  onSelect: (node: GraphNode) => void
}

export function Relations({ state, onSelect }: Props) {
  const t = useTranslations("UserMemorySettings.map")
  const entry = useTranslations("UserMemorySettings.entries")
  if (state.error)
    return (
      <div role="alert" className="text-xs text-destructive">
        {state.error}
        <Button size="sm" variant="ghost" onClick={state.retry}>
          {t("retry")}
        </Button>
      </div>
    )
  if (!state.data)
    return (
      <p role="status" className="text-xs text-muted-foreground">
        {entry("loading")}
      </p>
    )
  const { nodes, total } = state.data
  if (!nodes.length)
    return <p className="text-xs text-muted-foreground">{t("unavailable")}</p>
  return (
    <section className="min-w-0 text-xs">
      <h3 className="mb-2 font-medium">
        {t("connectionCount", { count: total, shown: nodes.length })}
      </h3>
      <ul className="max-h-64 overflow-auto border-l border-primary/30">
        {nodes.map((node) => (
          <li key={node.id} className="flex items-center">
            <span aria-hidden className="h-px w-3 shrink-0 bg-primary/30" />
            <button
              type="button"
              onClick={() => onSelect(node)}
              className="min-w-0 flex-1 rounded-md p-2 text-left hover:bg-muted"
            >
              <span className="flex flex-wrap items-center gap-1 font-medium text-primary">
                {t(node.relation)} · {t(node.document)}
                {node.cloud && (
                  <Cloud aria-label={t("cloud")} className="size-3" />
                )}
                <ArrowUpRight className="ml-auto size-3" />
              </span>
              <span className="my-1 line-clamp-2 text-sm [overflow-wrap:anywhere]">
                {node.content}
              </span>
              {node.relation === "topic" && (
                <span className="text-muted-foreground">
                  {t("topics", { keywords: node.terms.join(" · ") })}
                </span>
              )}
            </button>
          </li>
        ))}
      </ul>
    </section>
  )
}
