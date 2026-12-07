"use client"
import { useState } from "react"
import { useTranslations } from "next-intl"
import { ListTree } from "lucide-react"
import {
  Popover,
  PopoverTrigger,
  PopoverContent,
} from "@/components/ui/popover"
import { Button } from "@/components/ui/button"
import { flattenAssistantParts } from "./assistant-turn-timeline"
import type { AdaptedContentPart } from "@/lib/adapters/ai-elements-adapter"

interface Row {
  kind: string
  key: string
  group?: { role: string; timestamp: string; parts: AdaptedContentPart[] }
}

export function ExecutionIndex({
  items,
  jump,
  earlier,
  loadEarlier,
  loading,
}: {
  items: Row[]
  jump: (index: number) => void
  earlier: boolean
  loadEarlier: () => void
  loading: boolean
}) {
  const t = useTranslations("ConversationFeatures")
  const [open, setOpen] = useState(false)
  const entries = open
    ? items.flatMap((item, index) => {
        if (!item.group || item.group.role !== "assistant") return []
        const steps = flattenAssistantParts(item.group.parts).flatMap(
          (part) => {
            if (part.type === "tool-call") return [part.toolName]
            if (part.type === "reasoning") return [t("thinking")]
            return []
          }
        )
        return steps.length
          ? [{ key: item.key, index, time: item.group.timestamp, steps }]
          : []
      })
    : []
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button type="button" variant="ghost" size="sm">
          <ListTree className="size-4" />
          {t("timeline")}
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" className="max-h-96 overflow-auto">
        {earlier && (
          <Button
            variant="ghost"
            size="sm"
            disabled={loading}
            onClick={loadEarlier}
          >
            {t("earlier")}
          </Button>
        )}
        {!entries.length && (
          <p className="text-xs text-muted-foreground">{t("noSteps")}</p>
        )}
        <ol>
          {entries.map((entry) => (
            <li key={entry.key}>
              <button
                className="w-full rounded p-2 text-left hover:bg-muted"
                onClick={() => {
                  setOpen(false)
                  jump(entry.index)
                }}
              >
                <time
                  className="text-xs text-muted-foreground"
                  dateTime={entry.time}
                >
                  {new Date(entry.time).toLocaleString()}
                </time>
                <div
                  className="line-clamp-2 text-sm"
                  title={entry.steps.join(" → ")}
                >
                  {entry.steps.join(" → ")}
                </div>
              </button>
            </li>
          ))}
        </ol>
      </PopoverContent>
    </Popover>
  )
}
