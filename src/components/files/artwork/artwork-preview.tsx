"use client"

import { useRef, useState } from "react"
import { AlertCircle, Loader2, Pencil } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { ImagePreviewDialog } from "@/components/ui/image-preview-dialog"
import { PreviewAction } from "../preview-action"
import { PreviewToolbar } from "../preview-toolbar"
import { PreviewFullscreen } from "../preview-fullscreen"
import { usePreviewVisibility } from "../use-preview-resource"
import { useRightButtonPan } from "../image-preview-interactions"
import { LayerPanel } from "./layer-panel"
import type { ArtworkKind, ArtworkSource } from "./artwork-source"
import { useArtwork, useArtworkRender, useLayers } from "./use-artwork"

interface ArtworkProps {
  src: string
  title: string
  kind: ArtworkKind
}

export function ArtworkPreview(props: ArtworkProps) {
  const [attempt, setAttempt] = useState(0)
  const [full, setFull] = useState(false)
  return (
    <PreviewFullscreen
      open={full}
      onClose={() => setFull(false)}
      title={props.title}
    >
      <ArtworkSession
        key={`${props.kind}:${props.src}:${attempt}`}
        {...props}
        full={full}
        onFullscreen={() => setFull((value) => !value)}
        retry={() => setAttempt((n) => n + 1)}
      />
    </PreviewFullscreen>
  )
}

function ArtworkSession({
  src,
  title,
  kind,
  full,
  onFullscreen,
  retry,
}: Omit<ViewProps, "source"> & { src: string; retry: () => void }) {
  const { ref, visible } = usePreviewVisibility()
  const { source, error } = useArtwork(src, kind, visible)
  const t = useTranslations("Folder.artworkPreview")
  return (
    <div
      ref={ref}
      aria-label={title}
      className="@container flex h-full min-h-0 flex-col bg-background"
    >
      {source ? (
        <ArtworkView
          source={source}
          title={title}
          kind={kind}
          full={full}
          onFullscreen={onFullscreen}
        />
      ) : error === "network" && kind === "svg" ? (
        <RemoteSvg {...{ src, title, retry, full, onFullscreen }} />
      ) : error ? (
        <ArtworkFailure message={t(error)} retry={retry} />
      ) : (
        <Loading />
      )}
    </div>
  )
}

interface ViewProps extends Omit<ArtworkProps, "src"> {
  source: ArtworkSource
  full: boolean
  onFullscreen: () => void
}

function ArtworkView(props: ViewProps) {
  const { source, title, kind } = props
  const [zoom, setZoom] = useState(1)
  const [edit, setEdit] = useState(false)
  const { changes, ...panel } = useLayers(source, kind)
  const { image, failed, onError, busy } = useArtworkRender(source, changes)
  return (
    <>
      <ArtworkToolbar
        {...props}
        zoom={zoom}
        onZoom={setZoom}
        ready={!!image && !failed && !busy}
        onEdit={() => setEdit(true)}
      />
      <div
        className={
          panel.layers.length
            ? "flex min-h-0 flex-1 flex-col @lg:flex-row"
            : "flex min-h-0 flex-1 flex-col"
        }
      >
        <ArtworkCanvas
          {...{ image, failed, onError, busy, zoom, title }}
          reset={panel.changed ? panel.onReset : undefined}
        />
        <LayerPanel
          {...panel}
          ordered={!source.truncated && panel.layers.length > 1}
        />
      </div>
      {edit && image && (
        <ImagePreviewDialog
          src={image}
          alt={title}
          open
          onOpenChange={setEdit}
        />
      )}
    </>
  )
}

function ArtworkToolbar({
  kind,
  source,
  zoom,
  onZoom,
  full,
  onFullscreen,
  onEdit,
  ready,
}: ViewProps & {
  zoom: number
  onZoom: (value: number) => void
  onEdit: () => void
  ready: boolean
}) {
  const labels = useTranslations("Folder.chat.messageList")
  return (
    <PreviewToolbar
      zoom={zoom}
      onZoom={onZoom}
      isFullscreen={full}
      onFullscreen={onFullscreen}
    >
      <span className="px-1 text-xs font-medium text-muted-foreground">
        {kind.toUpperCase()}
      </span>
      {source.size && (
        <span className="text-xs tabular-nums text-muted-foreground">
          {source.size}
        </span>
      )}
      {kind === "svg" && (
        <PreviewAction
          label={labels("imageEditorTitle")}
          disabled={!ready}
          onClick={onEdit}
        >
          <Pencil className="size-4" />
        </PreviewAction>
      )}
    </PreviewToolbar>
  )
}

function ArtworkCanvas({
  image,
  failed,
  busy,
  reset,
  ...props
}: ReturnType<typeof useArtworkRender> & {
  zoom: number
  title: string
  reset?: () => void
}) {
  const t = useTranslations("Folder.artworkPreview")
  if (failed && !busy)
    return <ArtworkFailure message={t("invalid")} retry={reset} />
  if (!image) return <Loading />
  return (
    <div aria-busy={busy} className="relative flex min-h-0 min-w-0 flex-1">
      <ArtworkImage src={image} {...props} />
      {busy && (
        <Loader2 className="absolute top-2 right-2 size-4 animate-spin text-muted-foreground" />
      )}
    </div>
  )
}

function ArtworkImage({
  src,
  title,
  zoom,
  onError,
}: Pick<ArtworkProps, "src" | "title"> & {
  zoom: number
  onError: () => void
}) {
  const ref = useRef<HTMLDivElement>(null)
  const pan = useRightButtonPan(ref)
  const scale = `${zoom * 100}%`
  return (
    <div
      ref={ref}
      {...pan}
      className="flex min-h-0 min-w-0 flex-1 overflow-auto overscroll-contain bg-muted/25 p-4"
    >
      <div
        className="m-auto flex shrink-0 items-center justify-center"
        style={{ width: scale, height: scale }}
      >
        {/* eslint-disable-next-line @next/next/no-img-element */}
        <img
          alt={title}
          src={src}
          onError={onError}
          draggable={false}
          referrerPolicy="no-referrer"
          className="size-full object-contain [background-image:repeating-conic-gradient(var(--muted)_0%_25%,transparent_0%_50%)] [background-size:16px_16px]"
        />
      </div>
    </div>
  )
}

function Loading() {
  const t = useTranslations("Folder.chat.workspaceFiles")
  return (
    <div
      role="status"
      className="flex min-h-0 flex-1 items-center justify-center gap-2 text-xs text-muted-foreground"
    >
      <Loader2 className="size-4 animate-spin" />
      {t("loadingPreview")}
    </div>
  )
}

function ArtworkFailure({
  message,
  retry,
}: {
  message: string
  retry?: () => void
}) {
  const t = useTranslations("Folder.previewControls")
  return (
    <div
      role="alert"
      className="flex min-h-0 flex-1 flex-col items-center justify-center gap-3 overflow-auto px-6 text-center text-sm"
    >
      <AlertCircle className="size-6 text-muted-foreground" />
      <p className="max-w-sm">{message}</p>
      {retry && (
        <Button variant="outline" size="sm" onClick={retry}>
          {t("retry")}
        </Button>
      )}
    </div>
  )
}

function RemoteSvg({
  src,
  title,
  retry,
  full,
  onFullscreen,
}: Omit<ViewProps, "source" | "kind"> & { src: string; retry: () => void }) {
  const [failed, setFailed] = useState(false)
  const [zoom, setZoom] = useState(1)
  const t = useTranslations("Folder.artworkPreview")
  if (failed) return <ArtworkFailure message={t("network")} retry={retry} />
  return (
    <>
      <PreviewToolbar
        zoom={zoom}
        onZoom={setZoom}
        isFullscreen={full}
        onFullscreen={onFullscreen}
      />
      <ArtworkImage
        src={src}
        title={title}
        zoom={zoom}
        onError={() => setFailed(true)}
      />
      <p className="border-t px-3 py-2 text-xs text-muted-foreground">
        {t("svgImage")}
      </p>
    </>
  )
}
