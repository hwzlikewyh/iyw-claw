import { ArtworkError, type ArtworkSource } from "./artwork-source"
import { parsePsd, type PsdFile, type PsdLayer } from "./psd-structure"
import { previewScale, readPixels } from "./psd-pixels"

const BLENDS: Record<string, GlobalCompositeOperation> = {
  "mul ": "multiply",
  scrn: "screen",
  over: "overlay",
  dark: "darken",
  lite: "lighten",
  "div ": "color-dodge",
  idiv: "color-burn",
  hLit: "hard-light",
  sLit: "soft-light",
  diff: "difference",
  smud: "exclusion",
  "hue ": "hue",
  "sat ": "saturation",
  colr: "color",
  "lum ": "luminosity",
}
// 图层逐个解码到预览尺寸。允许六张 8K 画布，蒙版按实际面积计入。
const MAX_LAYER_PIXELS = 6 * 8192 ** 2
const MAX_LAYER_RECORDS = 500

export async function openPsd(
  bytes: ArrayBuffer,
  signal: AbortSignal
): Promise<ArtworkSource> {
  try {
    const doc = parsePsd(bytes)
    const available = canToggle(doc)
    const { composite, reconstructed } = await savedPreview(
      doc,
      signal,
      available
    )
    // 关闭预览前只保留需要重绘的图层数据。仅合成预览时尽早释放源缓冲区。
    if (!available)
      return {
        size: `${doc.width} × ${doc.height}`,
        layers: [],
        compositeOnly: doc.compositeOnly || doc.layers.length > 0,
        render: () => composite,
      }
    let task: AbortController | undefined
    return {
      size: `${doc.width} × ${doc.height}`,
      reconstructed,
      layers: doc.layers.map(previewLayer),
      render(changes) {
        task?.abort()
        if (!changes.size) return composite
        task = new AbortController()
        return compose(doc, changes, task.signal)
      },
      dispose() {
        task?.abort()
      },
    }
  } catch (error) {
    if (error instanceof ArtworkError) throw error
    throw new ArtworkError("psdError")
  }
}

function previewLayer(layer: PsdLayer) {
  const { id, name, visible, group, depth, disabled, opacity, mask, clipped } =
    layer
  return {
    id,
    name,
    visible,
    group,
    depth,
    disabled,
    opacity,
    clipped,
    hasMask: !!mask,
  }
}

function canToggle(doc: PsdFile) {
  if (!doc.layers.length || doc.layers.length > MAX_LAYER_RECORDS) return false
  let pixels = 0
  for (const layer of doc.layers) {
    if (layer.group || layer.disabled) continue
    pixels += layer.width * layer.height
    if (layer.mask) pixels += layer.mask.width * layer.mask.height
    if (pixels > MAX_LAYER_PIXELS) return false
  }
  return pixels > 0
}

async function savedPreview(
  doc: PsdFile,
  signal: AbortSignal,
  available: boolean
) {
  try {
    if (!doc.merged.length) throw new ArtworkError("psdError")
    const bitmap = await readPixels(doc, undefined, signal)
    const ctx = canvas(bitmap.width, bitmap.height)
    ctx.putImageData(bitmap, 0, 0)
    return { composite: await encode(ctx.canvas), reconstructed: false }
  } catch (error) {
    if (signal.aborted || !available) throw error
    return {
      composite: await compose(doc, new Set(), signal),
      reconstructed: true,
    }
  }
}

function canvas(width: number, height: number) {
  const element = document.createElement("canvas")
  element.width = Math.max(1, Math.round(width))
  element.height = Math.max(1, Math.round(height))
  const ctx = element.getContext("2d")
  if (!ctx) throw new ArtworkError("limit")
  return ctx
}

function encode(image: HTMLCanvasElement) {
  return new Promise<Blob>((resolve, reject) => {
    image.toBlob((blob) => {
      image.width = 0
      if (blob) resolve(blob)
      else reject(new ArtworkError("psdError"))
    }, "image/png")
  })
}

async function compose(
  doc: PsdFile,
  changes: ReadonlySet<string>,
  signal: AbortSignal
) {
  const scale = previewScale(doc)
  const ctx = canvas(doc.width * scale, doc.height * scale)
  const visible = new Set(
    doc.layers.filter((l) => l.visible !== changes.has(l.id)).map((l) => l.id)
  )
  const opacity = new Map(doc.layers.map((l) => [l.id, l.opacity]))
  for (const layer of doc.layers.slice().reverse()) {
    if (signal.aborted) throw new ArtworkError("invalid")
    if (layer.group || layer.disabled || !visible.has(layer.id)) continue
    if (!layer.parents.every((id) => visible.has(id))) continue
    const bitmap = await readPixels(doc, layer, signal)
    ctx.globalAlpha = layer.parents.reduce(
      (alpha, id) => alpha * (opacity.get(id) ?? 1),
      layer.opacity
    )
    ctx.globalCompositeOperation = BLENDS[layer.blend] ?? "source-over"
    drawLayer(ctx, bitmap, { layer, scale })
  }
  if (signal.aborted) throw new ArtworkError("invalid")
  return encode(ctx.canvas)
}

function drawLayer(
  ctx: CanvasRenderingContext2D,
  pixels: ImageData,
  { layer, scale }: { layer: PsdLayer; scale: number }
) {
  const temp = canvas(pixels.width, pixels.height)
  temp.putImageData(pixels, 0, 0)
  ctx.drawImage(
    temp.canvas,
    Math.round(layer.left * scale),
    Math.round(layer.top * scale)
  )
  temp.canvas.width = 0
}
