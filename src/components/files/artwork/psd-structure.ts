import { ArtworkError } from "./artwork-source"
import { PsdReader, readPsdResources } from "./psd-reader"
import type { PreviewLayer } from "./layer-panel"

// Adobe Photoshop File Formats Specification, PSD v1, big endian.
const PSD_VERSION = 1
const HEADER_RESERVED = 6
const MAX_CHANNELS = 56
const MAX_DIMENSION = 30_000
const MAX_PIXELS = 100_000_000
const MAX_LAYER_RECORDS = 1000
const MAX_NAME = 512
const MAX_BYTE = 255
const GROUP_END = 3
const HIDDEN = 2
const MASK_RELATIVE = 1
const MASK_DISABLED = 2
const TAG_HEADER = 12
const MAX_TAGS = 4096
const GLOBAL_ALIGNMENT = 4
const PASCAL_ALIGNMENT = 4
const RGB = 3
const GRAY = 1
const CMYK = 4
const INDEXED = 2
const COLOR_PLANES = new Map([
  [GRAY, 1],
  [RGB, 3],
  [CMYK, 4],
  [INDEXED, 1],
])

export interface PsdRect {
  left: number
  top: number
  width: number
  height: number
}

interface Channel {
  id: number
  length: number
  data?: Uint8Array
}

export interface PsdLayer extends PreviewLayer, PsdRect {
  blend: string
  opacity: number
  divider: number
  channels: Channel[]
  parents: string[]
  mask?: PsdRect & { color: number }
}

export interface PsdFile {
  width: number
  height: number
  bits: number
  planes: number
  count: number
  palette?: Uint8Array
  transparentIndex?: number
  alpha: boolean
  merged: Uint8Array
  layers: PsdLayer[]
  compositeOnly: boolean
}

function readHeader(file: PsdReader) {
  if (file.tag() !== "8BPS" || file.u16() !== PSD_VERSION)
    throw new ArtworkError("psdError")
  file.take(HEADER_RESERVED)
  const count = file.u16(),
    height = file.u32(),
    width = file.u32()
  const bits = file.u16(),
    mode = file.u16()
  const planes = COLOR_PLANES.get(mode)
  if (!planes || ![8, 16].includes(bits) || (mode === INDEXED && bits !== 8))
    throw new ArtworkError("psdMode")
  if (count < planes || count > MAX_CHANNELS) throw new ArtworkError("psdError")
  if (!validRect({ width, height })) throw new ArtworkError("limit")
  return { width, height, bits, count, planes, mode }
}

export function parsePsd(bytes: ArrayBuffer): PsdFile {
  const file = new PsdReader(new Uint8Array(bytes))
  const { mode, ...header } = readHeader(file)
  const colors = file.take(file.u32())
  const palette = mode === INDEXED ? colors : undefined
  if (palette && palette.length < 3 * (MAX_BYTE + 1))
    throw new ArtworkError("psdError")
  const { hasComposite, transparentIndex } = readPsdResources(file.section())
  const records = file.section()
  const merged = file.take(hasComposite ? file.remaining : 0)
  const doc: PsdFile = {
    ...header,
    palette,
    transparentIndex,
    merged,
    alpha: false,
    layers: [],
    compositeOnly: false,
  }
  try {
    if (records.remaining) readLayers(records, doc)
  } catch {
    // 即使私有图层记录无法识别，也保留独立的合成图。
    doc.layers = []
    doc.compositeOnly = true
  }
  return doc
}

function validRect({ width, height }: Pick<PsdRect, "width" | "height">) {
  return (
    width > 0 &&
    height > 0 &&
    width <= MAX_DIMENSION &&
    height <= MAX_DIMENSION &&
    width * height <= MAX_PIXELS
  )
}

// Photoshop 的 16 位图层可在全局附加信息 Lr16 内，主图层区可能为空。
function layerSection(records: PsdReader, bits: number) {
  const primary = records.section()
  if ((primary.remaining && bits === 8) || records.remaining < 4) return primary
  try {
    records.section()
    return taggedLayers(records, bits, primary)
  } catch (error) {
    if (!primary.remaining) throw error
    return primary
  }
}

function taggedLayers(records: PsdReader, bits: number, primary: PsdReader) {
  let remaining = MAX_TAGS
  let fallback = primary
  while (records.remaining >= TAG_HEADER && remaining-- > 0) {
    const { key, body } = readTag(records, GLOBAL_ALIGNMENT)
    if (key === "Lr16" && bits === 16 && body.remaining) return body
    if (key === "Layr" && !primary.remaining) fallback = body
  }
  return fallback
}

function readLayers(records: PsdReader, doc: PsdFile) {
  const data = layerSection(records, doc.bits)
  if (!data.remaining) return
  const count = data.i16()
  doc.alpha = count < 0
  if (Math.abs(count) > MAX_LAYER_RECORDS) throw new ArtworkError("limit")
  const layers = Array.from({ length: Math.abs(count) }, (_, i) =>
    readRecord(data, i)
  )
  for (const layer of layers) {
    for (const channel of layer.channels)
      channel.data = data.take(channel.length)
  }
  // PSD 从底层开始存放，按图层面板顺序还原组嵌套。
  const parents: string[] = []
  for (const layer of layers.reverse()) {
    if (layer.divider === GROUP_END) {
      parents.pop()
      continue
    }
    layer.parents = [...parents]
    layer.depth = parents.length
    if (layer.group) parents.push(layer.id)
    doc.layers.push(layer)
  }
}

function readRect(data: PsdReader): PsdRect {
  const top = data.i32(),
    left = data.i32()
  return { top, left, height: data.i32() - top, width: data.i32() - left }
}

function readRecord(data: PsdReader, index: number): PsdLayer {
  const rect = readRect(data)
  const count = data.u16()
  if (count > MAX_CHANNELS) throw new ArtworkError("limit")
  const channels = Array.from({ length: count }, () => ({
    id: data.i16(),
    length: data.u32(),
  }))
  if (data.tag() !== "8BIM") throw new ArtworkError("psdError")
  const blend = data.tag(),
    opacity = data.u8() / MAX_BYTE
  const clipped = data.u8() !== 0
  const visible = !(data.u8() & HIDDEN)
  data.u8()
  const extra = data.section()
  const mask = readMask(extra.section(), rect)
  extra.section()
  const name = readName(extra)
  const layer: PsdLayer = {
    ...rect,
    id: String(index),
    channels,
    blend,
    opacity,
    visible,
    mask,
    clipped,
    name,
    divider: 0,
    parents: [],
  }
  readAttributes(extra, layer)
  layer.group = layer.divider === 1 || layer.divider === 2
  layer.disabled =
    !layer.group &&
    (!validRect(rect) || !channels.some((c) => c.id === 0 && c.length > 2))
  return layer
}

function readMask(data: PsdReader, layer: PsdRect) {
  if (!data.remaining) return
  const bounds = readRect(data),
    color = data.u8(),
    flags = data.u8()
  if (flags & MASK_DISABLED || !validRect(bounds)) return
  if (flags & MASK_RELATIVE) {
    bounds.left += layer.left
    bounds.top += layer.top
  }
  return { ...bounds, color }
}

function readName(data: PsdReader) {
  const length = data.u8()
  const name = new TextDecoder("windows-1252").decode(data.take(length))
  data.take(
    (PASCAL_ALIGNMENT - ((1 + length) % PASCAL_ALIGNMENT)) % PASCAL_ALIGNMENT
  )
  return name
}

function readTag(data: PsdReader, alignment = 1) {
  const sig = data.tag(),
    key = data.tag()
  if (sig !== "8BIM" && sig !== "8B64") throw new ArtworkError("psdError")
  const body = data.section()
  const padding = (alignment - (body.remaining % alignment)) % alignment
  data.take(Math.min(padding, data.remaining))
  return { key, body }
}

function readAttributes(data: PsdReader, layer: PsdLayer) {
  let remaining = MAX_TAGS
  while (data.remaining >= TAG_HEADER && remaining-- > 0) {
    const { key, body } = readTag(data)
    if (key === "luni") {
      const count = Math.min(body.u32(), MAX_NAME)
      layer.name = new TextDecoder("utf-16be")
        .decode(body.take(count * 2))
        .replace(/\0+$/, "")
    }
    if (key === "lsct" || key === "lsdk") layer.divider = body.u32()
  }
}
