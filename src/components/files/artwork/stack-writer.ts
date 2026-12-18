import type { ExportLayer } from "./layer-export"
import { ArtworkError } from "./artwork-source"
import { dataUrl, readRaster } from "./artwork-save"
import { PsdWriter } from "./psd-writer"

const MAX_SVG_BYTES = 20 * 1024 * 1024
const MAX_PIXELS = 100_000_000
const SVG_NS = "http://www.w3.org/2000/svg"
const SUPPORTED = new Set(["image/png", "image/webp", "image/jpeg"])

function detectType(bytes: ArrayBuffer) {
  const head = Array.from(
    new Uint8Array(bytes, 0, Math.min(12, bytes.byteLength))
  )
  if (
    head[0] === 0x89 &&
    head[1] === 0x50 &&
    head[2] === 0x4e &&
    head[3] === 0x47
  )
    return "image/png"
  if (head[0] === 0xff && head[1] === 0xd8) return "image/jpeg"
  if (String.fromCharCode(...head.slice(8, 12)) === "WEBP") return "image/webp"
  return ""
}

class SvgWriter {
  private xml = document.implementation.createDocument(SVG_NS, "svg")
  private bytes = 0
  constructor(
    private width: number,
    private height: number
  ) {
    const root = this.xml.documentElement
    root.setAttribute("width", String(width))
    root.setAttribute("height", String(height))
    root.setAttribute("viewBox", ["0", "0", width, height].join(" "))
  }
  async add(layer: ExportLayer, blob: Blob) {
    this.bytes += Math.ceil(blob.size / 3) * 4
    if (this.bytes > MAX_SVG_BYTES) throw new ArtworkError("limit")
    const group = this.xml.createElementNS(SVG_NS, "g")
    group.setAttribute(
      "id",
      "layer-" + String(this.xml.documentElement.childElementCount + 1)
    )
    group.setAttribute("data-name", layer.name)
    if (!layer.visible) group.setAttribute("display", "none")
    const image = this.xml.createElementNS(SVG_NS, "image")
    image.setAttribute("width", String(this.width))
    image.setAttribute("height", String(this.height))
    image.setAttribute("href", await dataUrl(blob))
    group.appendChild(image)
    this.xml.documentElement.appendChild(group)
  }
  finish() {
    const text = new XMLSerializer().serializeToString(this.xml)
    const file = new Blob([text], { type: "image/svg+xml" })
    if (file.size > MAX_SVG_BYTES) throw new ArtworkError("limit")
    return file
  }
}

async function loadLayer(url: string, signal: AbortSignal) {
  const data = await readRaster(url, "layer", signal)
  const type = detectType(data)
  if (!SUPPORTED.has(type)) throw new ArtworkError("invalid")
  const blob = new Blob([data], { type })
  const image = await createImageBitmap(blob)
  return { image, blob }
}

export async function exportStack(
  layers: ExportLayer[],
  format: "svg" | "psd",
  signal: AbortSignal
) {
  let writer: PsdWriter | SvgWriter | undefined
  let size: string | undefined
  try {
    for (const layer of layers) {
      if (signal.aborted) throw new ArtworkError("invalid")
      const { image, blob } = await loadLayer(layer.src, signal)
      try {
        const { width, height } = image
        const dimensions = String(width) + "x" + height
        if (width * height > MAX_PIXELS) throw new ArtworkError("limit")
        if (size && size !== dimensions) throw new ArtworkError("invalid")
        size = dimensions
        writer ??=
          format === "svg"
            ? new SvgWriter(width, height)
            : new PsdWriter(width, height)
        if (writer instanceof PsdWriter) await writer.add(layer, image, signal)
        else await writer.add(layer, blob)
      } finally {
        image.close()
      }
    }
    if (!writer) throw new ArtworkError("invalid")
    return await writer.finish(signal)
  } finally {
    if (writer instanceof PsdWriter) writer.dispose()
  }
}
