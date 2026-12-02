"use client"

import { useMemo } from "react"
import { BookOpenText, FileSearch } from "lucide-react"
import { ComposerSourceChip } from "@/components/chat/composer-source-chip"
import { ReferenceBadge } from "@/components/chat/composer/badges/reference-badge"
import type { ReferenceKind } from "@/components/chat/composer/types"
import { usePluginPresentation } from "@/components/layout/plugin-presentation"
import { shareHistoryParts } from "@/lib/conversation-share/history-reference"
import { publicUserText } from "@/lib/conversation-share/history-text"
import { visibleUserText } from "@/lib/conversation-share/visible-text"

export function SharedUserText({ text }: { text: string }) {
  const catalog = usePluginPresentation()
  const parts = useMemo(() => {
    const body = visibleUserText(text)
    const saved = shareHistoryParts(body)
    return saved.some((part) => part.kind)
      ? saved
      : shareHistoryParts(publicUserText(body, catalog, new Map()))
  }, [text, catalog])
  return (
    <div className="whitespace-pre-wrap break-words text-sm">
      {parts.map(({ kind, text: label }, index) => {
        if (!kind) return <span key={index}>{label}</span>
        if (kind === "plugin" || kind === "skill" || kind === "expert") {
          return (
            <ComposerSourceChip
              key={index}
              kind={kind === "plugin" ? kind : "skill"}
              label={label}
            />
          )
        }
        if (kind === "knowledge" || kind === "resource") {
          const Icon = kind === "knowledge" ? BookOpenText : FileSearch
          return (
            <span
              key={index}
              className="inline-flex items-center gap-1 rounded-md border px-2 py-1 align-middle text-xs"
            >
              <Icon size={14} />
              {label}
            </span>
          )
        }
        return (
          <ReferenceBadge
            key={index}
            data={{
              refType: (kind === "folder" ? "file" : kind) as ReferenceKind,
              label,
              id: label,
              uri: null,
              meta: kind === "folder" ? { fileKind: "dir" } : null,
            }}
          />
        )
      })}
    </div>
  )
}
