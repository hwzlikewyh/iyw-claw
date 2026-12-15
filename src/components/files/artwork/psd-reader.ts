import { ArtworkError } from "./artwork-source"

const VERSION_INFO = 1057
const TRANSPARENCY_INDEX = 1047
const MIN_RESOURCE_BYTES = 12
const MAX_RESOURCES = 10_000

export class PsdReader {
  private pos = 0
  private data: DataView
  constructor(private bytes: Uint8Array) {
    this.data = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  }
  get remaining() {
    return this.bytes.length - this.pos
  }
  take(n: number) {
    if (n < 0 || n > this.remaining) throw new ArtworkError("psdError")
    this.pos += n
    return this.bytes.subarray(this.pos - n, this.pos)
  }
  u8() {
    return this.take(1)[0]
  }
  u16() {
    const n = this.data.getUint16(this.pos)
    this.pos += 2
    return n
  }
  i16() {
    const n = this.data.getInt16(this.pos)
    this.pos += 2
    return n
  }
  u32() {
    const n = this.data.getUint32(this.pos)
    this.pos += 4
    return n
  }
  i32() {
    const n = this.data.getInt32(this.pos)
    this.pos += 4
    return n
  }
  tag() {
    return String.fromCharCode(...this.take(4))
  }
  section() {
    return new PsdReader(this.take(this.u32()))
  }
}

// 图像资源名称和数据分别补齐到偶数个字节。
function readResource(data: PsdReader) {
  if (data.tag() !== "8BIM") return
  const id = data.u16()
  const nameLength = data.u8()
  const padding = (nameLength + 1) % 2
  if (data.remaining < nameLength + padding + 4) return
  data.take(nameLength + padding)
  const length = data.u32()
  if (length > data.remaining) return
  const body = new PsdReader(data.take(length))
  if (length % 2 && data.remaining) data.u8()
  return { id, body, length }
}

export function readPsdResources(data: PsdReader) {
  let hasComposite = true
  let transparentIndex: number | undefined
  let remaining = MAX_RESOURCES
  while (data.remaining >= MIN_RESOURCE_BYTES && remaining-- > 0) {
    const resource = readResource(data)
    if (!resource) break
    const { id, body, length } = resource
    if (id === VERSION_INFO && length >= 5 && body.u32() === 1)
      hasComposite = body.u8() !== 0
    if (id === TRANSPARENCY_INDEX && length >= 2) transparentIndex = body.u16()
  }
  return { hasComposite, transparentIndex }
}
