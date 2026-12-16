"use client"

import { useMemo, useEffect, useRef } from "react"
import { ChevronRight, Film, Layers, FileImage } from "lucide-react"
import { useTranslations } from "next-intl"
import type { AdaptedContentPart } from "@/lib/adapters/ai-elements-adapter"
import { useArtworkOpener } from "@/contexts/artwork-panel-context"
import {
  generatedArtwork,
  resultIdentity,
} from "../files/artwork/generated-artwork"

interface Props {
  parts: AdaptedContentPart[]
  conversationId: number
  live: boolean
}

export function ArtworkResults({ parts, conversationId, live }: Props) {
  const results = useMemo(() => generatedArtwork(parts), [parts])
  const open = useArtworkOpener()
  const t = useTranslations("Folder.artworkPreview")
  const seen = useRef(new Set<string>())
  const wasLive = useRef(live)
  useEffect(() => {
    const fresh = results.filter((r) => !seen.current.has(resultIdentity(r)))
    for (const r of fresh) seen.current.add(resultIdentity(r))
    const latest = fresh[fresh.length - 1]
    if ((wasLive.current || live) && latest && open) {
      open(
        { results, index: results.indexOf(latest) },
        { conversationId, automatic: true }
      )
    }
    wasLive.current = live
  }, [results, conversationId, live, open])
  if (!open || !results.length) return null
  return (
    <div className="flex flex-wrap gap-2" aria-label={t("title")}>
      {results.map((result, index) => {
        const Icon =
          result.kind === "layers"
            ? Layers
            : result.kind === "gif"
              ? Film
              : FileImage
        const label =
          result.kind === "layers"
            ? t("layerPreview", { count: result.urls.length })
            : t("viewFile", { format: result.kind.toUpperCase() })
        return (
          <button
            type="button"
            key={index}
            className="flex max-w-full items-center gap-2 rounded-lg border bg-background px-3 py-2 text-xs shadow-xs transition-colors hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring"
            onClick={() => open({ results, index }, { conversationId })}
            title={t("openSidebar")}
          >
            <Icon
              className="size-4 shrink-0 text-muted-foreground"
              aria-hidden
            />
            <span className="truncate font-medium">{label}</span>
            {results.length > 1 && (
              <span className="text-muted-foreground">{index + 1}</span>
            )}
            <ChevronRight
              className="size-3.5 shrink-0 text-muted-foreground"
              aria-hidden
            />
          </button>
        )
      })}
    </div>
  )
}
