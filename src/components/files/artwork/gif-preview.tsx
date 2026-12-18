"use client"

import { useState, type RefObject } from "react"
import {
  ChevronLeft,
  ChevronRight,
  Download,
  Loader2,
  Pause,
  Play,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { PreviewAction } from "../preview-action"
import { PreviewFullscreen } from "../preview-fullscreen"
import { PreviewToolbar } from "../preview-toolbar"
import { usePreviewVisibility } from "../use-preview-resource"
import { useGif, useGifCanvas, type Issue } from "./use-gif"
import { saveArtwork } from "./artwork-save"
import type { GifSource } from "./gif-source"

interface GifProps {
  src: string
  title: string
  expectedFrames?: number
}
export function GifPreview(props: GifProps) {
  const [full, setFull] = useState(false)
  return (
    <PreviewFullscreen
      open={full}
      onClose={() => setFull(false)}
      title={props.title}
    >
      <GifSession
        key={props.src}
        {...props}
        full={full}
        toggle={() => setFull((v) => !v)}
      />
    </PreviewFullscreen>
  )
}

function GifSession(props: GifProps & { full: boolean; toggle: () => void }) {
  const { visible, ref } = usePreviewVisibility()
  const [retry, setRetry] = useState(0)
  return (
    <div ref={ref} className="flex h-full min-h-0 flex-col bg-background">
      {visible && (
        <GifPlayer
          {...props}
          key={retry}
          retry={() => setRetry((v) => v + 1)}
        />
      )}
    </div>
  )
}

async function downloadGif(
  source: GifSource,
  title: string,
  failed: (value: Issue) => void
) {
  try {
    await saveArtwork(
      source.blob,
      /\.gif$/i.test(title) ? title.split(/[/\\]/).pop()! : "animation.gif"
    )
  } catch {
    failed("saveError")
  }
}

type PlayerProps = GifProps & {
  full: boolean
  toggle: () => void
  retry: () => void
}

function GifPlayer(props: PlayerProps) {
  const { src, title, expectedFrames, full, toggle, retry } = props
  const t = useTranslations("Folder.artworkPreview")
  const { source, url, issue } = useGif(src)
  const [zoom, setZoom] = useState(1)
  const [failed, setFailed] = useState<Issue | null>(null)
  const [index, setIndex] = useState(0)
  const [playing, setPlaying] = useState(
    () => !window.matchMedia("(prefers-reduced-motion: reduce)").matches
  )
  const canvas = useGifCanvas(
    source,
    { index, playing },
    { setIndex, setFailed }
  )
  const error = issue ?? failed
  return (
    <>
      <PreviewToolbar
        zoom={zoom}
        onZoom={setZoom}
        isFullscreen={full}
        onFullscreen={toggle}
      >
        <span className="px-1 text-xs">GIF</span>
        {source && (
          <PreviewAction
            label={t("download")}
            onClick={() => void downloadGif(source, title, setFailed)}
          >
            <Download className="size-4" />
          </PreviewAction>
        )}
      </PreviewToolbar>
      <GifCanvas
        {...{ error, zoom, retry, canvas, title, source, url, setFailed }}
      />
      {!error && source?.decoder && (
        <Playback
          frames={source.frames}
          {...{ index, setIndex, playing, setPlaying }}
        />
      )}
      {!error && (source || url) && <GifInfo {...{ source, expectedFrames }} />}
    </>
  )
}

interface GifCanvasProps {
  error?: Issue | null
  zoom: number
  retry: () => void
  canvas: RefObject<HTMLCanvasElement | null>
  title: string
  source?: GifSource
  url?: string
  setFailed: (issue: Issue) => void
}
function GifCanvas(props: GifCanvasProps) {
  const { error, zoom, retry, canvas, title, source, url, setFailed } = props
  const t = useTranslations("Folder.artworkPreview")
  const scale = String(zoom * 100) + "%"

  return error ? (
    <div className="m-auto space-y-2 p-4 text-center text-xs" role="alert">
      <p>{t(error)}</p>
      <Button variant="outline" size="sm" onClick={retry}>
        {t("retry")}
      </Button>
    </div>
  ) : (
    <div className="min-h-0 min-w-0 flex-1 overflow-auto bg-muted/30 p-3">
      <div
        className="m-auto grid place-items-center"
        style={{ width: scale, height: scale }}
      >
        {source?.decoder ? (
          <canvas
            ref={canvas}
            width={source.width}
            height={source.height}
            aria-label={title}
            role="img"
            className="size-full object-contain"
          />
        ) : url ? (
          /* eslint-disable-next-line @next/next/no-img-element */
          <img
            alt={title}
            src={url}
            className="size-full object-contain"
            draggable={false}
            referrerPolicy="no-referrer"
            onError={() => setFailed("gifInvalid")}
          />
        ) : (
          <Loader2 className="size-5 animate-spin" />
        )}
      </div>
    </div>
  )
}

function GifInfo({
  source,
  expectedFrames,
}: {
  source?: GifSource
  expectedFrames?: number
}) {
  const t = useTranslations("Folder.artworkPreview")
  return (
    <footer
      role="status"
      className="space-y-1 border-t px-3 py-2 text-xs text-muted-foreground tabular-nums"
    >
      {source && (
        <div className="flex flex-wrap justify-between gap-1">
          <span>
            {source.width} × {source.height}
          </span>
          <span>{t("gifFrames", { count: source.frames })}</span>
        </div>
      )}
      {source?.frames === 1 ? (
        <p>{t("gifStill")}</p>
      ) : (
        !source?.decoder && <p>{t("gifNative")}</p>
      )}
      {source && expectedFrames && source.frames !== expectedFrames && (
        <p>{t("gifMismatched")}</p>
      )}
    </footer>
  )
}

interface PlaybackProps {
  index: number
  playing: boolean
  frames: number
  setIndex: (value: number) => void
  setPlaying: (value: boolean) => void
}

function Playback({
  index,
  playing,
  frames,
  setIndex,
  setPlaying,
}: PlaybackProps) {
  const t = useTranslations("Folder.artworkPreview")
  const seek = (frame: number) => {
    setPlaying(false)
    setIndex((frames + frame) % frames)
  }
  return (
    <div className="flex shrink-0 flex-wrap items-center justify-center gap-1 border-t p-2">
      <PreviewAction label={t("prev")} onClick={() => seek(index - 1)}>
        <ChevronLeft className="size-4" />
      </PreviewAction>
      <PreviewAction
        label={t(playing ? "pause" : "play")}
        onClick={() => setPlaying(!playing)}
      >
        {playing ? <Pause className="size-4" /> : <Play className="size-4" />}
      </PreviewAction>
      <PreviewAction label={t("next")} onClick={() => seek(index + 1)}>
        <ChevronRight className="size-4" />
      </PreviewAction>
      <input
        type="range"
        aria-label={t("scrub")}
        min={0}
        max={frames - 1}
        value={index}
        onChange={(e) => seek(e.target.valueAsNumber)}
        className="min-w-16 flex-1 accent-primary"
      />
      <span className="text-xs tabular-nums">
        {index + 1} / {frames}
      </span>
    </div>
  )
}
