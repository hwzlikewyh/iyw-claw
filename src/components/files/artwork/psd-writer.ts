import { ArtworkError } from "./artwork-source"
import { writePlanes } from "./psd-packbits"
import type { ExportLayer } from "./layer-export"

// PSD v1 的通道、长度、图层偏移均使用大端。按条带提取通道，避免同时保留多张全幅位图。
const MAX_BYTES = 256 * 1024 * 1024
const MAX_PIXELS = 8192 ** 2
const MAX_EDGE = 16384
const STRIP_PIXELS = 512 * 1024
const CHANNELS = [0, 1, 2, -1]
const ALPHA = 3
const RGBA = 4
const FULL = 255
const ALIGN = 4
const FLAG_VISIBLE = 8
const FLAG_HIDDEN = 10
type Surface = CanvasRenderingContext2D
type Plane = { index: number; matte: boolean }
type LayerRecord = { header: Blob; channels: Blob[] }

function word(value: number) {
  const bytes = new Uint8Array(2)
  new DataView(bytes.buffer).setUint16(0, value)
  return bytes
}

function long(value: number) {
  const bytes = new Uint8Array(4)
  new DataView(bytes.buffer).setUint32(0, value)
  return bytes
}

function padded(data: Blob) {
  return new Blob([data, new Uint8Array((ALIGN - (data.size % ALIGN)) % ALIGN)])
}

function layerNames(label: string) {
  const fallback = label.replace(/[^ -~]/g, "?").slice(0, FULL)
  const pascal = padded(new Blob([new Uint8Array([fallback.length]), fallback]))
  const unicode = new Uint8Array(label.length * 2)
  const view = new DataView(unicode.buffer)
  for (let i = 0; i < label.length; i++)
    view.setUint16(i * 2, label.charCodeAt(i))
  const body = padded(new Blob([long(label.length), unicode]))
  return new Blob([long(0), long(0), pascal, "8BIMluni", long(body.size), body])
}

function record(canvas: HTMLCanvasElement, layer: ExportLayer, planes: Blob[]) {
  const names = layerNames(layer.name)
  const flags = layer.visible ? FLAG_VISIBLE : FLAG_HIDDEN
  return new Blob([
    long(0),
    long(0),
    long(canvas.height),
    long(canvas.width),
    word(CHANNELS.length),
    ...planes.flatMap((plane, i) => [word(CHANNELS[i]), long(plane.size)]),
    "8BIMnorm",
    new Uint8Array([FULL, 0, flags, 0]),
    long(names.size),
    names,
  ])
}

function channelStrip(pixels: Uint8ClampedArray, plane: Plane) {
  const bytes = new Uint8Array(pixels.length / RGBA)
  for (let i = 0; i < bytes.length; i++) {
    const offset = i * RGBA
    const value = pixels[offset + plane.index]
    const a = pixels[offset + ALPHA]
    bytes[i] = plane.matte
      ? Math.round(FULL + ((value - FULL) * a) / FULL)
      : value
  }
  return bytes
}

function channelStream(ctx: Surface, plane: Plane, signal: AbortSignal) {
  const { width, height } = ctx.canvas
  const rows = Math.max(1, Math.floor(STRIP_PIXELS / width))
  let y = 0
  return new ReadableStream<Uint8Array<ArrayBuffer>>({
    async pull(controller) {
      if (signal.aborted) throw new ArtworkError("invalid")
      if (y >= height) return controller.close()
      const count = Math.min(rows, height - y)
      const data = ctx.getImageData(0, y, width, count).data
      controller.enqueue(channelStrip(data, plane))
      y += count
      if (y < height) await new Promise<void>((done) => setTimeout(done, 0))
    },
  })
}

function surface(width: number, height: number) {
  if (
    !width ||
    !height ||
    Math.max(width, height) > MAX_EDGE ||
    width * height > MAX_PIXELS
  )
    throw new ArtworkError("limit")
  const canvas = document.createElement("canvas")
  canvas.width = width
  canvas.height = height
  const ctx = canvas.getContext("2d", { willReadFrequently: true })
  if (!ctx) throw new ArtworkError("limit")
  return ctx
}

export class PsdWriter {
  private layers: LayerRecord[] = []
  private composite: Surface
  private bytes = 0
  constructor(width: number, height: number) {
    this.composite = surface(width, height)
  }
  async add(layer: ExportLayer, image: ImageBitmap, signal: AbortSignal) {
    const scratch = surface(image.width, image.height)
    try {
      scratch.drawImage(image, 0, 0)
      if (layer.visible) this.composite.drawImage(image, 0, 0)
      const channels: Blob[] = []
      for (const id of CHANNELS) {
        const plane = await writePlanes({
          width: image.width,
          height: image.height,
          budget: MAX_BYTES - this.bytes,
          channels: 1,
          stream: () =>
            channelStream(
              scratch,
              { index: id === -1 ? ALPHA : id, matte: false },
              signal
            ),
        })
        this.bytes += plane.size
        if (this.bytes > MAX_BYTES) throw new ArtworkError("limit")
        channels.push(plane)
      }
      this.layers.push({
        header: record(scratch.canvas, layer, channels),
        channels,
      })
    } finally {
      scratch.canvas.width = 0
    }
  }
  async finish(signal: AbortSignal) {
    const { width, height } = this.composite.canvas
    const header = new Blob([
      "8BPS",
      word(1),
      new Uint8Array(6),
      word(RGBA),
      long(height),
      long(width),
      word(8),
      word(3),
      long(0),
      long(0),
    ])
    const info = padded(
      new Blob([
        word(-this.layers.length),
        ...this.layers.map((item) => item.header),
        ...this.layers.flatMap((item) => item.channels),
      ])
    )
    const mask = new Blob([long(info.size), info, long(0)])
    const composite = await writePlanes({
      channels: RGBA,
      width,
      height,
      budget: MAX_BYTES - header.size - mask.size - 4,
      stream: (index) =>
        channelStream(
          this.composite,
          { index, matte: index !== ALPHA },
          signal
        ),
    })
    const file = new Blob([header, long(mask.size), mask, composite], {
      type: "image/vnd.adobe.photoshop",
    })
    if (file.size > MAX_BYTES) throw new ArtworkError("limit")
    return file
  }
  dispose() {
    this.composite.canvas.width = 0
    this.layers = []
  }
}
