import { ArtworkError } from "./artwork-source"
import { PsdReader } from "./psd-reader"
import { openPsdZip } from "./psd-zip"
import type { PsdFile, PsdLayer } from "./psd-structure"

const BYTE = 255
const ROW_COUNT_BYTES = 2
const PACKBITS_REPEAT = 128
const PACKBITS_OFFSET = 257
const RGBA = 4
const FRAME_MS = 12
const MAX_PREVIEW_PIXELS = 8_000_000
const MAX_PREVIEW_EDGE = 4096

interface Sample {
  width: number
  height: number
  scale: number
  bits: number
  count: number
  signal: AbortSignal
}

export function previewScale(file: PsdFile) {
  return Math.min(
    1,
    MAX_PREVIEW_EDGE / Math.max(file.width, file.height),
    Math.sqrt(MAX_PREVIEW_PIXELS / (file.width * file.height))
  )
}

export async function readPixels(
  file: PsdFile,
  layer: PsdLayer | undefined,
  signal: AbortSignal
) {
  const { width, height } = layer ?? file
  const f = {
    width,
    height,
    bits: file.bits,
    count: layer ? 1 : file.count,
    scale: previewScale(file),
    signal,
  }
  const channels = layer
    ? await readLayerPlanes(layer, f)
    : await readPlanes(file.merged, f, file.planes + Number(file.alpha))
  if (!channels[0]) throw new ArtworkError("psdError")
  const image = new ImageData(scaled(width, f.scale), scaled(height, f.scale))
  const alpha = channels[layer ? -1 : file.planes]
  fillPixels(image.data, channels, file)
  if (alpha) applyAlpha(image.data, alpha, !layer && file.planes === 3)
  if (layer?.mask) await maskPixels(layer, f, image)
  return image
}

function scaled(value: number, scale: number) {
  return Math.max(1, Math.round(value * scale))
}

async function readLayerPlanes(layer: PsdLayer, format: Sample) {
  const channels: Uint8Array[] = []
  for (const channel of layer.channels) {
    if (channel.id < -1 || channel.id > 3 || !channel.data?.length) continue
    channels[channel.id] = (await readPlanes(channel.data, format, 1))[0]
  }
  return channels
}

async function readPlanes(bytes: Uint8Array, format: Sample, wanted: number) {
  const data = new PsdReader(bytes)
  const compression = data.u16()
  if (compression > 3) throw new ArtworkError("psdError")
  const rows = format.height * format.count
  const lengths =
    compression === 1 ? new PsdReader(data.take(rows * ROW_COUNT_BYTES)) : null
  const expected = rows * format.width * (format.bits / 8)
  const zip =
    compression >= 2 ? openPsdZip(data, expected, format.signal) : null
  const channels: Uint8Array[] = []
  try {
    const source = { data, lengths, zip }
    for (let n = 0; n < Math.min(wanted, format.count); n++) {
      channels.push(await samplePlane(format, source, compression === 3))
    }
    if (zip && channels.length === format.count) await zip.finish()
    return channels
  } finally {
    zip?.close()
  }
}

interface RowSource {
  data: PsdReader
  lengths: PsdReader | null
  zip: ReturnType<typeof openPsdZip> | null
}

function readRawRow(source: RowSource, row: Uint8Array, selected: boolean) {
  const { data, lengths } = source
  const src = data.take(lengths ? lengths.u16() : row.length)
  if (!selected) return
  if (lengths) unpack(src, row)
  else row.set(src)
}

async function samplePlane(
  format: Sample,
  source: RowSource,
  prediction: boolean
) {
  const { width, height, scale, bits, signal } = format
  const w = scaled(width, scale),
    h = scaled(height, scale)
  checkPreviewSize(w, h)
  const stride = bits / 8
  const plane = new Uint8Array(w * h),
    row = new Uint8Array(width * stride)
  let target = 0
  let last = performance.now()
  for (let y = 0; y < height; y++) {
    const selected = target < h && Math.floor((target * height) / h) === y
    if (source.zip) await source.zip.readRow(row)
    else readRawRow(source, row, selected)
    if (!selected) continue
    if (prediction) undoPrediction(row, stride)
    for (let x = 0; x < w; x++)
      plane[target * w + x] = row[Math.floor((x * width) / w) * stride]
    target++
    if (performance.now() - last > FRAME_MS) {
      await new Promise<void>((resolve) => setTimeout(resolve, 0))
      last = performance.now()
    }
    if (signal.aborted) throw new ArtworkError("invalid")
  }
  return plane
}

function checkPreviewSize(width: number, height: number) {
  if (
    Math.max(width, height) > MAX_PREVIEW_EDGE ||
    width * height > MAX_PREVIEW_PIXELS + MAX_PREVIEW_EDGE
  )
    throw new ArtworkError("limit")
}

function unpack(src: Uint8Array, row: Uint8Array) {
  let i = 0,
    pos = 0
  while (i < src.length && pos < row.length) {
    const code = src[i++]
    if (code === PACKBITS_REPEAT) continue
    const literal = code < PACKBITS_REPEAT
    const length = literal ? code + 1 : PACKBITS_OFFSET - code
    const end = i + (literal ? length : 1)
    if (end > src.length || pos + length > row.length)
      throw new ArtworkError("psdError")
    if (literal) row.set(src.subarray(i, end), pos)
    else row.fill(src[i], pos, pos + length)
    i = end
    pos += length
  }
  if (pos !== row.length) throw new ArtworkError("psdError")
}

function undoPrediction(row: Uint8Array, stride: number) {
  if (stride === 1) {
    for (let i = 1; i < row.length; i++) row[i] += row[i - 1]
    return
  }
  const view = new DataView(row.buffer)
  for (let i = stride; i < row.length; i += stride)
    view.setUint16(i, view.getUint16(i) + view.getUint16(i - stride))
}

function fillPixels(
  out: Uint8ClampedArray,
  planes: Uint8Array[],
  file: PsdFile
) {
  for (let i = 0; i < file.planes; i++) {
    if (!planes[i]) throw new ArtworkError("psdError")
  }
  const [r, g, b, k] = planes
  if (file.palette) return indexedPixels(out, r, file)
  const green = g ?? r
  const blue = b ?? r
  for (let i = 0; i < r.length; i++) {
    const j = i * RGBA
    const key = file.planes === 4 ? k[i] / BYTE : 1
    out[j] = r[i] * key
    out[j + 1] = green[i] * key
    out[j + 2] = blue[i] * key
    out[j + 3] = BYTE
  }
}

function indexedPixels(
  out: Uint8ClampedArray,
  indices: Uint8Array,
  file: PsdFile
) {
  const { palette, transparentIndex } = file
  if (!palette) throw new ArtworkError("psdError")
  const entries = BYTE + 1
  for (let i = 0; i < indices.length; i++) {
    const j = i * RGBA
    const index = indices[i]
    out[j] = palette[index]
    out[j + 1] = palette[entries + index]
    out[j + 2] = palette[2 * entries + index]
    out[j + 3] = transparentIndex === index ? 0 : BYTE
  }
}

function applyAlpha(
  pixels: Uint8ClampedArray,
  alpha: Uint8Array,
  unmatte: boolean
) {
  for (let i = 0; i < alpha.length; i++) {
    const index = RGBA * i
    const a = alpha[i]
    pixels[index + 3] = a
    if (!unmatte || !a || a === BYTE) continue
    for (let k = index; k < index + 3; k++)
      pixels[k] = BYTE + ((pixels[k] - BYTE) * BYTE) / a
  }
}

async function maskPixels(layer: PsdLayer, format: Sample, image: ImageData) {
  const mask = layer.mask
  const bytes = layer.channels.find((c) => c.id === -2)?.data
  if (!mask || !bytes?.length) return
  const values = await readPlanes(bytes, { ...format, ...mask }, 1)
  const w = scaled(mask.width, format.scale),
    h = scaled(mask.height, format.scale)
  const left = Math.round((layer.left - mask.left) * format.scale)
  const top = Math.round((layer.top - mask.top) * format.scale)
  for (let i = 0; i < image.width * image.height; i++) {
    const x = (i % image.width) + left,
      y = Math.floor(i / image.width) + top
    const opacity =
      x >= 0 && x < w && y >= 0 && y < h ? values[0][y * w + x] : mask.color
    image.data[i * RGBA + 3] *= opacity / BYTE
  }
}
