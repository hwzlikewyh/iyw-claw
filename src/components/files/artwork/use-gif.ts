import { useEffect, useRef, useState } from "react"
import { acquirePreviewSlot } from "../preview-task-slots"
import { ArtworkError } from "./artwork-source"
import { openGif, type GifSource } from "./gif-source"
const MIN_DELAY = 20
const DEFAULT_MICROS = 100_000
const MICROS_PER_MS = 1000

export type Issue = "limit" | "network" | "gifInvalid" | "saveError"
type GifState = { source?: GifSource; issue?: Issue; url?: string }

export function useGif(src: string) {
  const [state, setState] = useState<GifState>({})
  useEffect(() => {
    const controller = new AbortController()
    let release: (() => void) | undefined
    let asset: GifSource | undefined
    let url: string | undefined
    async function run() {
      release = await acquirePreviewSlot(controller.signal)
      if (controller.signal.aborted) return release()
      asset = await openGif(src, controller.signal)
      if (controller.signal.aborted) return asset.decoder?.close()
      if (!asset.decoder) url = URL.createObjectURL(asset.blob)
      setState({ source: asset, url })
    }
    void run().catch((err: unknown) => {
      release?.()
      if (controller.signal.aborted) return
      if (err instanceof ArtworkError && err.reason === "network") {
        setState({ url: src })
      } else
        setState({
          issue:
            err instanceof ArtworkError && err.reason === "limit"
              ? "limit"
              : "gifInvalid",
        })
    })
    return () => {
      controller.abort()
      asset?.decoder?.close()
      if (url) URL.revokeObjectURL(url)
      release?.()
    }
  }, [src])
  return state
}

export function useGifCanvas(
  source: GifSource | undefined,
  { index, playing }: { index: number; playing: boolean },
  {
    setIndex,
    setFailed,
  }: { setIndex: (index: number) => void; setFailed: (error: Issue) => void }
) {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const decoder = source?.decoder
    const ctx = ref.current?.getContext("2d")
    if (!source || !decoder || !ctx) return
    let active = true
    let timer: number | undefined
    void decoder
      .decode({ frameIndex: index })
      .then(({ image }) => {
        try {
          if (!active) return
          ctx.clearRect(0, 0, source.width, source.height)
          ctx.drawImage(image, 0, 0)
          const delay = Math.max(
            MIN_DELAY,
            (image.duration || DEFAULT_MICROS) / MICROS_PER_MS
          )
          if (playing)
            timer = window.setTimeout(
              () => setIndex((index + 1) % source.frames),
              delay
            )
        } finally {
          image.close()
        }
      })
      .catch(() => {
        if (active) setFailed("gifInvalid")
      })
    return () => {
      active = false
      window.clearTimeout(timer)
    }
  }, [index, playing, source, setIndex, setFailed])
  return ref
}
