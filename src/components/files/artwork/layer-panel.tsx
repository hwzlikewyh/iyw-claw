"use client"

import { useState } from "react"
import {
  ChevronDown,
  Eye,
  EyeOff,
  Folder,
  Layers,
  RotateCcw,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { PreviewAction } from "../preview-action"
import { cn } from "@/lib/utils"

export interface PreviewLayer {
  id: string
  name: string
  visible: boolean
  depth?: number
  group?: boolean
  disabled?: boolean
}

interface LayerPanelProps {
  layers: PreviewLayer[]
  changed: boolean
  onToggle: (id: string) => void
  onReset: () => void
  note?: string
}

export function LayerPanel(props: LayerPanelProps) {
  const { layers, onToggle, note } = props
  const t = useTranslations("Folder.artworkPreview")
  const [open, setOpen] = useState(true)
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
        "flex max-h-[38%] shrink-0 flex-col border-t bg-background @lg:max-h-full @lg:border-t-0 @lg:border-l",
        open ? "@lg:w-52" : "@lg:w-10"
      )}
    >
      <LayerHeading open={open} onOpen={setOpen} {...props} />
      {open && (
        <div className="min-h-0 overflow-auto overscroll-contain border-t px-1 py-1">
          {layers.map((layer, index) => (
            <LayerRow
              key={layer.id}
              layer={layer}
              index={index}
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
      {open && (
        <PreviewAction label={t("reset")} onClick={onReset} disabled={!changed}>
          <RotateCcw className="size-3.5" />
        </PreviewAction>
      )}
    </div>
  )
}

const INDENT_PX = 12
const MAX_INDENT = 6

function LayerRow({
  layer,
  index,
  onToggle,
}: {
  layer: PreviewLayer
  index: number
  onToggle: LayerPanelProps["onToggle"]
}) {
  const t = useTranslations("Folder.artworkPreview")
  const name = layer.name || t("unnamed", { number: index + 1 })
  const Icon = layer.visible ? Eye : EyeOff
  return (
    <button
      type="button"
      title={name}
      aria-label={name}
      aria-pressed={layer.visible}
      disabled={layer.disabled}
      onClick={() => onToggle(layer.id)}
      className={cn(
        "flex min-h-8 w-full items-center gap-2 rounded-md px-2 text-left text-xs hover:bg-muted focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-50",
        !layer.visible && "text-muted-foreground"
      )}
    >
      <Icon aria-hidden className="size-3.5 shrink-0" />
      <span
        style={{
          paddingInlineStart:
            Math.min(layer.depth ?? 0, MAX_INDENT) * INDENT_PX,
        }}
        className="flex min-w-0 items-center gap-1.5"
      >
        {layer.group && <Folder className="size-3.5 shrink-0" />}
        <span className="truncate">{name}</span>
      </span>
    </button>
  )
}
