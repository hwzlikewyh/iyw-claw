import { ArtworkError } from "./artwork-source"
import { readRaster } from "./artwork-save"

export type GifSource = {
  blob: Blob
  frames: number
  width: number
  height: number
  decoder?: ImageDecoder
}
const MAX_PIXELS = 16_000_000
const MAX_FRAMES = 2000
const HEADER = 13
const COLOR_TABLE = 128
const COLORS_MASK = 7
const IMAGE_DESCRIPTOR = 0x2c
const EXTENSION = 0x21
const TRAILER = 0x3b
const IMAGE_HEADER = 9

function tableSize(packed: number) {
  return packed & COLOR_TABLE ? 3 * (2 << (packed & COLORS_MASK)) : 0
}

function gifHeader(bytes: Uint8Array) {
  const magic = String.fromCharCode(...bytes.subarray(0, 6))
  if (bytes.length < HEADER || !["GIF87a", "GIF89a"].includes(magic))
    throw new ArtworkError("invalid")
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const width = view.getUint16(6, true)
  const height = view.getUint16(8, true)
  if (!width || !height || width * height > MAX_PIXELS)
    throw new ArtworkError("limit")
  return { width, height }
}

// 按 GIF 数据块边界计帧。颜色表或 LZW 压缩数据中的分隔符不计入帧数。
export function gifMetadata(bytes: Uint8Array) {
  const size = gifHeader(bytes)
  let cursor = HEADER + tableSize(bytes[10])
  let frames = 0
  while (cursor < bytes.length) {
    const block = bytes[cursor++]
    if (block === TRAILER && frames) return { ...size, frames }
    if (block === IMAGE_DESCRIPTOR) {
      if (++frames > MAX_FRAMES) throw new ArtworkError("limit")
      cursor += IMAGE_HEADER + tableSize(bytes[cursor + IMAGE_HEADER - 1]) + 1
    } else if (block === EXTENSION) cursor++
    else throw new ArtworkError("invalid")
    while (cursor < bytes.length && bytes[cursor]) cursor += bytes[cursor] + 1
    cursor++
  }
  throw new ArtworkError("invalid")
}

export async function openGif(
  src: string,
  signal: AbortSignal
): Promise<GifSource> {
  const data = await readRaster(src, "gif", signal)
  const meta = gifMetadata(new Uint8Array(data))
  const blob = new Blob([data], { type: "image/gif" })
  const source = { ...meta, blob }
  if (typeof ImageDecoder === "undefined" || meta.frames === 1) return source
  if (signal.aborted) throw new ArtworkError("invalid")
  if (!(await ImageDecoder.isTypeSupported(blob.type).catch(() => false)))
    return source
  const decoder = new ImageDecoder({
    type: blob.type,
    data,
    preferAnimation: true,
  })
  const close = () => decoder.close()
  signal.addEventListener("abort", close, { once: true })
  try {
    await Promise.all([decoder.tracks.ready, decoder.completed])
    if (
      !signal.aborted &&
      decoder.tracks.selectedTrack?.frameCount === meta.frames
    )
      return { ...source, decoder }
  } catch {
    if (signal.aborted) throw new ArtworkError("invalid")
  } finally {
    signal.removeEventListener("abort", close)
  }
  close()
  return source
}
