import { ChevronDown, Eye, EyeOff, Folder, ScanEye } from "lucide-react"
import { useTranslations } from "next-intl"
import { PreviewAction } from "../preview-action"
import { cn } from "@/lib/utils"
import type { LayerPanelProps } from "./layer-panel"
import type { LayerRowData } from "./layer-tree"

const INDENT_PX = 12
const MAX_INDENT = 5
type RowProps = Pick<
  LayerPanelProps,
  "onToggle" | "onSolo" | "solo" | "ordered"
> & {
  row: LayerRowData
  fold: (id: string) => void
}

export function LayerRow(props: RowProps) {
  const { row, onToggle, onSolo, solo } = props
  const { layer, muted } = row
  const t = useTranslations("Folder.artworkPreview")
  const name =
    layer.name ||
    t(layer.group ? "labelGroup" : "unnamed", { number: row.index + 1 })
  const selected = solo === layer.id
  const hint = [muted ? t("hiddenParent") : row.parent, name]
    .filter(Boolean)
    .join(" / ")
  return (
    <div
      className={cn(
        "flex min-h-10 items-center gap-1 rounded-md px-1 py-0.5 text-xs hover:bg-muted/70",
        selected && "bg-accent",
        (!layer.visible || muted) && "text-muted-foreground"
      )}
    >
      <VisibilityButton {...{ row, onToggle, name, hint }} />
      <RowContent {...props} name={name} hint={hint} />
      {onSolo && !layer.group && (
        <PreviewAction
          disabled={layer.disabled}
          label={selected ? t("restoreSolo") : t("solo", { name })}
          aria-pressed={selected}
          onClick={() => onSolo(layer.id)}
        >
          <ScanEye className="size-3.5" />
        </PreviewAction>
      )}
    </div>
  )
}

type Caption = { name: string; hint: string }

function VisibilityButton({
  row,
  onToggle,
  name,
  hint,
}: Pick<RowProps, "row" | "onToggle"> & Caption) {
  const { layer, muted } = row
  const Icon = layer.visible ? Eye : EyeOff
  if (layer.readonlyGroup) return <span className="w-6" />
  return (
    <button
      type="button"
      aria-pressed={layer.visible}
      aria-label={name}
      title={hint}
      disabled={layer.disabled}
      className="grid size-6 shrink-0 place-items-center rounded hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-40"
      onClick={() => onToggle(layer.id)}
    >
      <Icon aria-hidden className={cn("size-3.5", muted && "opacity-40")} />
    </button>
  )
}

function RowContent({
  row,
  name,
  hint,
  fold,
  ordered,
  onToggle,
}: RowProps & Caption) {
  const { layer, level, hasChildren, folded } = row
  const t = useTranslations("Folder.artworkPreview")
  return (
    <div
      className="flex min-w-0 flex-1 items-center"
      style={{ paddingInlineStart: Math.min(level, MAX_INDENT) * INDENT_PX }}
    >
      {level > 0 && (
        <span
          aria-hidden
          className="mr-1 h-3 w-2 shrink-0 self-start rounded-bl border-b border-l border-muted-foreground/40"
        />
      )}
      {hasChildren && (
        <button
          type="button"
          aria-expanded={!folded}
          aria-label={t(folded ? "expandGroup" : "collapseGroup", { name })}
          onClick={() => fold(layer.id)}
          className="grid size-5 shrink-0 place-items-center rounded hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
        >
          <ChevronDown className={cn("size-3.5", folded && "-rotate-90")} />
        </button>
      )}
      <button
        type="button"
        title={hint}
        disabled={layer.disabled}
        className="flex min-w-0 flex-1 items-center gap-1.5 rounded text-left focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50"
        onClick={() =>
          layer.readonlyGroup ? fold(layer.id) : onToggle(layer.id)
        }
      >
        <LayerInfo {...{ row, name, ordered }} />
      </button>
    </div>
  )
}

function useLayerDescription({ layer, muted }: LayerRowData) {
  const t = useTranslations("Folder.artworkPreview")
  const percent =
    layer.opacity === undefined ? 100 : Math.round(layer.opacity * 100)
  const info = [
    muted ? t("hiddenParent") : null,
    layer.hasMask ? t("mask") : null,
    layer.clipped ? t("clip") : null,
    percent < 100 ? t("opacity", { percent }) : null,
  ]
    .filter(Boolean)
    .join(" · ")
  return info
}

function LayerInfo({
  row,
  name,
  ordered,
}: {
  row: LayerRowData
  name: string
  ordered?: boolean
}) {
  const t = useTranslations("Folder.artworkPreview")
  const { layer } = row
  const info = useLayerDescription(row)
  return (
    <>
      {layer.group && <Folder className="size-3.5 shrink-0" />}
      {layer.thumbnail && (
        /* eslint-disable-next-line @next/next/no-img-element */
        <img
          alt=""
          src={layer.thumbnail}
          referrerPolicy="no-referrer"
          className="size-8 shrink-0 rounded border bg-muted object-contain"
        />
      )}
      <span className="min-w-0 flex-1 py-1">
        <span className={cn("block truncate", layer.group && "font-medium")}>
          {name}
        </span>
        {info && (
          <span className="block truncate text-[10px] text-muted-foreground">
            {info}
          </span>
        )}
      </span>
      {ordered && row.edge && (
        <span className="shrink-0 rounded bg-muted px-1 py-0.5 text-[10px] text-muted-foreground">
          {t(row.edge)}
        </span>
      )}
    </>
  )
}
