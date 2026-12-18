"use client"

import { useState, type ReactNode } from "react"
import { ChevronDown, Layers, RotateCcw } from "lucide-react"
import { useTranslations } from "next-intl"
import { PreviewAction } from "../preview-action"
import { cn } from "@/lib/utils"
import { layerRows } from "./layer-tree"
import { LayerRow } from "./layer-row"

export interface PreviewLayer {
  id: string
  name: string
  visible: boolean
  depth?: number
  group?: boolean
  disabled?: boolean
  opacity?: number
  clipped?: boolean
  hasMask?: boolean
  thumbnail?: string
  readonlyGroup?: boolean
}

export interface LayerPanelProps {
  layers: PreviewLayer[]
  changed: boolean
  onToggle: (id: string) => void
  onReset: () => void
  note?: string
  actions?: ReactNode
  onSolo?: (id: string) => void
  solo?: string | null
  ordered?: boolean
}

function useLayerRows(layers: PreviewLayer[]) {
  const [collapsed, setCollapsed] = useState<ReadonlySet<string>>(new Set())
  const rows = layerRows(layers, collapsed)
  const fold = (id: string) =>
    setCollapsed((previous) => {
      const next = new Set(previous)
      if (!next.delete(id)) next.add(id)
      return next
    })
  return { rows, fold }
}

export function LayerPanel(props: LayerPanelProps) {
  const { layers, onToggle, note } = props
  const t = useTranslations("Folder.artworkPreview")
  const [open, setOpen] = useState(true)
  const { rows, fold } = useLayerRows(layers)
  if (!layers.length) {
    return (
      <p
        role="status"
        className="border-t px-3 py-2 text-xs text-muted-foreground"
      >
        {note ?? t("flat")}
      </p>
    )
  }
  return (
    <aside
      aria-label={t("layers")}
      className={cn(
        "flex max-h-[46%] min-h-0 shrink-0 flex-col border-t bg-background @lg:max-h-full @lg:border-t-0 @lg:border-l",
        open ? "@lg:w-56" : "@lg:w-10"
      )}
    >
      <LayerHeading open={open} onOpen={setOpen} {...props} />
      {open && (
        <div className="min-h-0 overflow-auto overscroll-contain border-t px-1 py-1">
          {rows.map((row) => (
            <LayerRow
              key={row.layer.id}
              row={row}
              fold={fold}
              ordered={props.ordered}
              onSolo={props.onSolo}
              solo={props.solo}
              onToggle={onToggle}
            />
          ))}
          {note && (
            <p
              role="status"
              className="px-2 py-2 text-xs leading-relaxed text-muted-foreground"
            >
              {note}
            </p>
          )}
        </div>
      )}
    </aside>
  )
}

function LayerHeading({
  open,
  onOpen,
  changed,
  onReset,
  layers,
  actions,
}: LayerPanelProps & {
  open: boolean
  onOpen: (value: boolean) => void
}) {
  const t = useTranslations("Folder.artworkPreview")
  return (
    <div className="flex min-h-10 items-center gap-1 px-1">
      <button
        type="button"
        aria-expanded={open}
        aria-label={t("layers")}
        title={t("layers")}
        className="flex h-8 min-w-0 flex-1 items-center gap-2 rounded-md px-2 text-xs font-medium hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring"
        onClick={() => onOpen(!open)}
      >
        <Layers className="size-4 shrink-0" />
        <span className={cn("truncate", !open && "@lg:hidden")}>
          {t("layers")} · {layers.length}
        </span>
        <ChevronDown
          className={cn(
            "ml-auto size-3.5 shrink-0",
            !open && "-rotate-90 @lg:hidden"
          )}
        />
      </button>
      {open && actions}
      {open && (
        <PreviewAction label={t("reset")} onClick={onReset} disabled={!changed}>
          <RotateCcw className="size-3.5" />
        </PreviewAction>
      )}
    </div>
  )
}
