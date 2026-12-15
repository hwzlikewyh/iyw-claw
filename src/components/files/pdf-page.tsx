"use client"

import { useEffect, useImperativeHandle, type Ref } from "react"
import { useTranslations } from "next-intl"
import type { PDFDocumentProxy } from "pdfjs-dist"
import { usePdfViewer } from "./use-pdf-viewer"
import { useIllustratorLayers } from "./artwork/use-illustrator-layers"
import { LayerPanel } from "./artwork/layer-panel"
import "pdfjs-dist/legacy/web/pdf_viewer.css"
import "./pdf-legacy-colors.css"

export interface PdfPagesHandle {
  goToPage: (pageNumber: number) => void
}

export function PdfPages({
  ref,
  document,
  initialPage,
  illustrator,
  zoom,
  onPageChange,
  onError,
}: {
  ref: Ref<PdfPagesHandle>
  document: PDFDocumentProxy
  initialPage: number
  illustrator?: boolean
  zoom: number
  onPageChange: (pageNumber: number) => void
  onError?: () => void
}) {
  const { containerRef, error, goToPage, viewerRef } = usePdfViewer({
    document,
    initialPage,
    zoom,
    onPageChange,
  })
  const panel = useIllustratorLayers(viewerRef, illustrator ? document : null)
  useImperativeHandle(ref, () => ({ goToPage }), [goToPage])
  useEffect(() => {
    if (error) onError?.()
  }, [error, onError])
  const t = useTranslations("Folder.chat.workspaceFiles")
  return (
    <div className="@container flex min-h-0 flex-1 flex-col bg-muted/30">
      {error && (
        <p role="alert" className="shrink-0 p-4 text-sm text-destructive">
          {t("previewError")}
        </p>
      )}
      <div
        className={
          panel?.layers.length
            ? "flex min-h-0 flex-1 flex-col @lg:flex-row"
            : "flex min-h-0 flex-1 flex-col"
        }
      >
        <div className="relative min-h-0 min-w-0 flex-1">
          <div
            ref={containerRef}
            tabIndex={0}
            className="absolute inset-0 overflow-auto overscroll-contain [overflow-anchor:none]"
          >
            <div className="pdfViewer py-4 [&_.page]:box-content" />
          </div>
        </div>
        {panel && <LayerPanel {...panel} />}
      </div>
    </div>
  )
}
