"use client"

import { useState } from "react"
import { ArrowDownUp, Loader2, RotateCcw } from "lucide-react"
import { useTranslations } from "next-intl"
import { PreviewAction } from "../preview-action"
import { PreviewToolbar } from "../preview-toolbar"
import { PreviewFullscreen } from "../preview-fullscreen"
import { LayerPanel, type PreviewLayer } from "./layer-panel"
import type { ArtworkResult } from "./generated-artwork"
import { LayerExport } from "./layer-export"

type Stack = Extract<ArtworkResult, { kind: "layers" }>
type Dimensions = { width: number; height: number }
interface Entry extends PreviewLayer {
  src: string
}
interface CanvasProps {
  layers: Entry[]
  solo: string | null
  zoom: number
  mismatch: boolean
  onMeasure: (id: string, size: Dimensions | null) => void
}

export function LayerStack({ result }: { result: Stack }) {
  const t = useTranslations("Folder.artworkPreview")
  const [full, setFull] = useState(false)
  return (
    <PreviewFullscreen
      open={full}
      onClose={() => setFull(false)}
      title={t("stack")}
    >
      <StackContent
        result={result}
        full={full}
        toggle={() => setFull((value) => !value)}
      />
    </PreviewFullscreen>
  )
}

function useStack(result: Stack) {
  const { hidden, reverse, solo, setHidden, setSolo, setReverse, reset } =
    useVisibility()
  const stack = useStackImages(result, hidden, reverse)
  const { layers, mismatch } = stack
  const t = useTranslations("Folder.artworkPreview")
  const selected =
    solo ?? (mismatch ? (layers.find((l) => !l.disabled)?.id ?? null) : null)
  const visible = layers.map((layer) => ({
    ...layer,
    visible:
      !layer.disabled &&
      (selected === null ? layer.visible : layer.id === selected),
  }))
  const onToggle = (id: string) => {
    if (mismatch) return setSolo(id)
    setSolo(null)
    setHidden((prev) => toggleHidden(prev, id))
  }
  return {
    ...stack,
    layers: visible,
    exportLayers: layers,
    solo: selected,
    panel: {
      ordered: layers.length > 1,
      layers: visible.slice().reverse(),
      solo: selected,
      changed: reverse || !!hidden.size || solo !== null,
      onSolo: mismatch
        ? undefined
        : (id: string) => setSolo(id === selected ? null : id),
      onToggle,
      onReset: reset,
      actions: (
        <PreviewAction
          label={t("reverse")}
          disabled={mismatch || layers.length < 2}
          aria-pressed={reverse}
          onClick={() => setReverse((v) => !v)}
        >
          <ArrowDownUp className="size-3.5" />
        </PreviewAction>
      ),
    },
  }
}

function toggleHidden(prev: Set<string>, id: string) {
  const next = new Set(prev)
  if (!next.delete(id)) next.add(id)
  return next
}

function useVisibility() {
  const [hidden, setHidden] = useState<Set<string>>(new Set())
  const [reverse, setReverse] = useState(false)
  const [solo, setSolo] = useState<string | null>(null)
  const reset = () => {
    setSolo(null)
    setHidden(new Set())
    setReverse(false)
  }
  return { hidden, reverse, solo, setHidden, setSolo, setReverse, reset }
}

function useStackImages(result: Stack, hidden: Set<string>, reverse: boolean) {
  const t = useTranslations("Folder.artworkPreview")
  const [sizes, setSizes] = useState<Record<string, Dimensions | null>>({})
  const layers: Entry[] = result.urls.map((url, i) => ({
    id: String(i),
    src: url,
    thumbnail: sizes[i] ? url : undefined,
    name: result.names[i] || t("unnamed", { number: i + 1 }),
    visible: !hidden.has(String(i)),
    disabled: sizes[i] === null,
  }))
  if (reverse) layers.reverse()
  const measured = Object.values(sizes)
  const size = measured.find((value) => value != null)
  const mismatch = measured.some(
    (value) =>
      value && (value.width !== size?.width || value.height !== size.height)
  )
  return {
    layers,
    size,
    mismatch,
    reverse,
    pending: measured.length < layers.length,
    failed: measured.includes(null),
    onMeasure: (id: string, value: Dimensions | null) =>
      setSizes((old) => ({ ...old, [id]: value })),
  }
}

function StackContent({
  result,
  full,
  toggle,
}: {
  result: Stack
  full: boolean
  toggle: () => void
}) {
  const [attempt, retry] = useState(0)
  return (
    <StackView
      key={attempt}
      {...{ result, full, toggle }}
      retry={() => retry((n) => n + 1)}
    />
  )
}

function StackView({
  result,
  full,
  toggle,
  retry,
}: {
  result: Stack
  full: boolean
  toggle: () => void
  retry: () => void
}) {
  const state = useStack(result)
  const [zoom, setZoom] = useState(1)
  const ready =
    !state.pending &&
    !state.failed &&
    !state.mismatch &&
    state.layers.length >= 2
  return (
    <div className="@container flex h-full min-h-0 flex-col">
      <PreviewToolbar
        zoom={zoom}
        onZoom={setZoom}
        onFullscreen={toggle}
        isFullscreen={full}
      >
        {state.size && (
          <span className="text-xs text-muted-foreground tabular-nums">
            {state.size.width} × {state.size.height}
          </span>
        )}
      </PreviewToolbar>
      <div className="flex min-h-0 flex-1 flex-col @lg:flex-row">
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <StackCaption state={state} />
          <StackCanvas {...state} zoom={zoom} />
          <StackStatus state={state} result={result} retry={retry} />
        </div>
        <LayerPanel {...state.panel} />
      </div>
      {ready && <LayerExport layers={state.exportLayers} />}
    </div>
  )
}

function StackCaption({ state }: { state: ReturnType<typeof useStack> }) {
  const t = useTranslations("Folder.artworkPreview")
  const shown = state.layers.filter((layer) => layer.visible).length
  const selected = state.layers.find((layer) => layer.id === state.solo)
  return (
    <div className="flex shrink-0 items-center gap-2 px-3 py-2 text-xs">
      <span className="min-w-0 flex-1 truncate font-medium">
        {selected?.name ?? t("compositeView")}
      </span>
      <span className="text-muted-foreground tabular-nums">
        {t("visibleOf", { shown, total: state.layers.length })}
      </span>
    </div>
  )
}

function StackStatus({
  state,
  result,
  retry,
}: {
  state: ReturnType<typeof useStack>
  result: Stack
  retry: () => void
}) {
  const t = useTranslations("Folder.artworkPreview")
  let text = result.uncertainOrder ? t("assumedOrder") : t("order")
  if (result.partial) text = t("incomplete")
  if (state.mismatch) text = t("mismatch")
  if (state.failed) text = t("notLoaded")
  return (
    <div
      role="status"
      className="flex shrink-0 items-center gap-1 px-3 py-2 text-xs leading-snug text-muted-foreground"
    >
      {state.pending && (
        <Loader2 aria-hidden className="size-3.5 shrink-0 animate-spin" />
      )}
      <span className="flex-1">{text}</span>
      {state.failed && (
        <PreviewAction label={t("retry")} onClick={retry}>
          <RotateCcw className="size-3.5" />
        </PreviewAction>
      )}
    </div>
  )
}

function StackCanvas({ layers, zoom, onMeasure }: CanvasProps) {
  const t = useTranslations("Folder.artworkPreview")
  const scale = String(zoom * 100) + "%"
  return (
    <div className="relative min-h-0 min-w-0 flex-1 overflow-auto overscroll-contain bg-muted/30 p-2">
      <div
        className="relative m-auto [background-image:repeating-conic-gradient(var(--muted)_0%_25%,transparent_0%_50%)] [background-size:16px_16px]"
        style={{ width: scale, height: scale }}
      >
        {layers.map((layer) => (
          /* eslint-disable-next-line @next/next/no-img-element */
          <img
            key={layer.id}
            alt={layer.name}
            src={layer.src}
            draggable={false}
            referrerPolicy="no-referrer"
            onLoad={({ currentTarget: img }) =>
              onMeasure(layer.id, {
                width: img.naturalWidth,
                height: img.naturalHeight,
              })
            }
            onError={() => onMeasure(layer.id, null)}
            className="absolute inset-0 size-full object-contain"
            style={{ visibility: layer.visible ? "visible" : "hidden" }}
          />
        ))}
        {!layers.some((layer) => layer.visible) && (
          <span className="absolute inset-0 grid place-items-center text-xs text-muted-foreground">
            {t("noVisible")}
          </span>
        )}
      </div>
    </div>
  )
}
