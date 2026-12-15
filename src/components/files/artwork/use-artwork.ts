import { useEffect, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { acquirePreviewSlot } from "../preview-task-slots"
import {
  ArtworkError,
  readArtwork,
  type ArtworkKind,
  type ArtworkSource,
} from "./artwork-source"

interface LoadState {
  source?: ArtworkSource
  error?: ArtworkError["reason"]
}

export function useLayers(source: ArtworkSource, kind: ArtworkKind) {
  const t = useTranslations("Folder.artworkPreview")
  const [changes, setChanges] = useState<ReadonlySet<string>>(new Set())
  const layers = source.layers.map((layer) => ({
    ...layer,
    visible: changes.has(layer.id) !== layer.visible,
  }))
  let note: string | undefined
  if (source.truncated) note = t("layerLimit", { count: layers.length })
  else if (source.compositeOnly) note = t("composite")
  else if (source.reconstructed) note = t("reconstructed")
  else if (kind === "psd" && changes.size) note = t("approximate")
  return {
    changes,
    layers,
    note,
    onToggle(id: string) {
      setChanges((current) => {
        const next = new Set(current)
        if (!next.delete(id)) next.add(id)
        return next
      })
    },
    onReset: () => setChanges(new Set()),
    changed: changes.size > 0,
  }
}

export function useArtwork(src: string, kind: ArtworkKind, visible: boolean) {
  const [state, setState] = useState<LoadState>({})
  useEffect(() => {
    if (!visible) return
    const controller = new AbortController()
    const { signal } = controller
    let release: (() => void) | undefined
    let source: ArtworkSource | undefined
    const load = async () => {
      release = await acquirePreviewSlot(signal)
      if (signal.aborted) return release()
      const bytes = await readArtwork(src, kind, signal)
      if (signal.aborted) return
      source = await openArtwork(bytes, kind, signal)
      if (signal.aborted) return source.dispose?.()
      setState({ source })
    }
    void load().catch((reason: unknown) => {
      release?.()
      if (signal.aborted) return
      const error = reason instanceof ArtworkError ? reason.reason : "invalid"
      console.warn("[preview] artwork load failed", { kind, error })
      setState({ error })
    })
    return () => {
      controller.abort()
      source?.dispose?.()
      release?.()
      setState({})
    }
  }, [src, kind, visible])
  return state
}

async function openArtwork(
  bytes: ArrayBuffer,
  kind: ArtworkKind,
  signal: AbortSignal
) {
  if (kind === "svg") {
    const { openSvg } = await import("./svg-source")
    if (signal.aborted) throw new ArtworkError("invalid")
    return openSvg(bytes)
  }
  const { openPsd } = await import("./psd-source")
  if (signal.aborted) throw new ArtworkError("invalid")
  return openPsd(bytes, signal)
}

export function useArtworkRender(
  source: ArtworkSource,
  changes: ReadonlySet<string>
) {
  const currentUrl = useRef<string | undefined>(undefined)
  const [frame, setFrame] = useState<{
    changes: ReadonlySet<string>
    url?: string
    failed?: boolean
  }>()
  useEffect(() => {
    let active = true
    const render = async () => {
      const blob = await source.render(changes)
      if (!active) return
      const url = URL.createObjectURL(blob)
      if (currentUrl.current) URL.revokeObjectURL(currentUrl.current)
      currentUrl.current = url
      setFrame({ changes, url })
    }
    void render().catch(() => {
      if (active) setFrame({ changes, failed: true })
    })
    return () => {
      active = false
    }
  }, [source, changes])
  const image = frame?.url
  useEffect(
    () => () => {
      if (currentUrl.current) URL.revokeObjectURL(currentUrl.current)
      currentUrl.current = undefined
    },
    []
  )
  return {
    image,
    failed: !!frame?.failed,
    busy: frame?.changes !== changes,
    onError: () =>
      setFrame((previous) =>
        previous?.url === image && previous
          ? { ...previous, failed: true }
          : previous
      ),
  }
}
