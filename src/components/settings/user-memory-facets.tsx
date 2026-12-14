"use client"

import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import type { UserMemoryEntry } from "@/lib/user-memory-entries"

const facets = [
  "all",
  "preferences",
  "global",
  "workspace",
  "generated",
] as const
export type Facet = (typeof facets)[number]

// 关键词只用于浏览，不改变记忆的可信度或写回画像。
const preference =
  /偏好|喜欢|讨厌|习惯|倾向|默认|不要|希望|请用|优先|风格|\b(prefer\w*|likes?|dislikes?|avoid|always|never|default|style)\b/i

export function matchesFacet(entry: UserMemoryEntry, facet: Facet) {
  switch (facet) {
    case "preferences":
      return preference.test(entry.content)
    case "global":
      return entry.scopeType === "global"
    case "workspace":
      return entry.scopeType === "workspace"
    case "generated":
      return entry.generated
    default:
      return true
  }
}

interface Props {
  entries: UserMemoryEntry[]
  facet: Facet
  onChange: (value: Facet) => void
  disabled: boolean
}

export function MemoryFacets({ entries, facet, onChange, disabled }: Props) {
  const t = useTranslations("UserMemorySettings.overview")
  return (
    <div role="group" aria-label={t("filter")} className="space-y-1">
      <div className="flex flex-wrap gap-1">
        {facets.map((key) => {
          const count = entries.filter((entry) =>
            matchesFacet(entry, key)
          ).length
          if (!count && key !== facet) return null
          return (
            <Button
              key={key}
              type="button"
              size="sm"
              variant={key === facet ? "secondary" : "ghost"}
              aria-pressed={key === facet}
              disabled={disabled || !count}
              onClick={() => onChange(key)}
            >
              {t(key)}{" "}
              <span className="text-xs tabular-nums text-muted-foreground">
                {count}
              </span>
            </Button>
          )
        })}
      </div>
      <p className="text-xs text-muted-foreground">
        {t(facet === "preferences" ? "heuristic" : "filter")}
      </p>
    </div>
  )
}
