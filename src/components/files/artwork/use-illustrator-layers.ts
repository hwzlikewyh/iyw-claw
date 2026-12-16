import { useEffect, useState, type RefObject } from "react"
import type { PDFDocumentProxy } from "pdfjs-dist"
import type { PDFViewer } from "pdfjs-dist/legacy/web/pdf_viewer.mjs"
import type { PreviewLayer } from "./layer-panel"

type PdfLayers = Awaited<
  ReturnType<PDFDocumentProxy["getOptionalContentConfig"]>
>
type LayerConfig = {
  source: PDFDocumentProxy
  layers: PreviewLayer[]
  changed: boolean
  onToggle: (id: string) => void
  onReset: () => void
}

function initialVisibility(config: PdfLayers) {
  return new Map(
    readLayers(config)
      .filter((l) => !l.readonlyGroup)
      .map((l) => [l.id, l.visible])
  )
}

export function useIllustratorLayers(
  viewerRef: RefObject<PDFViewer | null>,
  source: PDFDocumentProxy | null
) {
  const [state, setState] = useState<LayerConfig | null>(null)
  useEffect(() => {
    const viewer = viewerRef.current
    if (!source || !viewer) return
    let active = true
    void Promise.resolve(viewer.firstPagePromise)
      .then(() => (active ? viewer.optionalContentConfigPromise : null))
      .then((config) => {
        if (!active || !config) return
        const initial = initialVisibility(config)
        const update = (refresh: boolean) => {
          if (!active) return
          if (refresh)
            viewer.optionalContentConfigPromise = Promise.resolve(config)
          const layers = readLayers(config)
          setState({
            source,
            layers,
            changed: layers.some(
              (l) => !l.readonlyGroup && initial.get(l.id) !== l.visible
            ),
            onToggle(id) {
              config.setVisibility(id, !config.getGroup(id)?.visible)
              update(true)
            },
            onReset() {
              initial.forEach((visible, id) =>
                config.setVisibility(id, visible, false)
              )
              update(true)
            },
          })
        }
        update(false)
      })
      .catch(() => {
        if (active)
          console.warn("[preview] Illustrator layer metadata unavailable")
      })
    return () => {
      active = false
    }
  }, [source, viewerRef])
  return state?.source === source ? state : null
}

function readLayers(config: PdfLayers): PreviewLayer[] {
  const layers: PreviewLayer[] = []
  const seen = new Set<string>()
  const visit = (order: unknown, depth: number) => {
    if (!Array.isArray(order)) return
    for (const item of order) {
      if (typeof item !== "string") {
        const named = typeof item?.name === "string" && item.name.trim()
        if (named)
          layers.push({
            id: "section-" + layers.length,
            name: item.name,
            depth,
            group: true,
            readonlyGroup: true,
            visible: true,
          })
        visit(item?.order, depth + Number(!!named))
        continue
      }
      const group = config.getGroup(item)
      if (!group || seen.has(item)) continue
      seen.add(item)
      layers.push({
        id: item,
        name: String(group.name ?? ""),
        depth,
        visible: !!group.visible,
      })
    }
  }
  visit(config.getOrder(), 0)
  for (const [key] of config) visit([key], 0)
  return layers
}
