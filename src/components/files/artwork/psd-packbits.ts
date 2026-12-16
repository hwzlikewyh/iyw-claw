import { ArtworkError } from "./artwork-source"

const MAX_RUN = 128
const MIN_REPEAT = 3
const REPEAT_OFFSET = 257
const LENGTH_BYTES = 2
const COMPRESSION_RLE = 1

// 每行独立编码，长重复段用负控制字节，短段合并到最长 128 字节的字面段。
function packRow(row: Uint8Array, dest: Uint8Array, offset: number) {
  let x = 0
  while (x < row.length) {
    const start = x
    if (isRun(row, x)) {
      const end = Math.min(start + MAX_RUN, row.length)
      while (x < end && row[x] === row[start]) x++
      dest[offset++] = REPEAT_OFFSET - (x - start)
      dest[offset++] = row[start]
    } else {
      const end = Math.min(start + MAX_RUN, row.length)
      while (x < end && !isRun(row, x)) x++
      dest[offset++] = x - start - 1
      dest.set(row.subarray(start, x), offset)
      offset += x - start
    }
  }
  return offset
}

function isRun(row: Uint8Array, x: number) {
  return (
    x + MIN_REPEAT <= row.length &&
    row[x] === row[x + 1] &&
    row[x] === row[x + 2]
  )
}

function encodeStrip(
  data: Uint8Array,
  width: number,
  header: { view: DataView; offset: number }
) {
  const rows = data.length / width
  const maxRow = width + Math.ceil(width / MAX_RUN)
  const bytes = new Uint8Array(maxRow * rows)
  let pos = 0
  for (let index = 0; index < rows; index++) {
    const row = data.subarray(index * width, (index + 1) * width)
    const next = packRow(row, bytes, pos)
    header.view.setUint16(header.offset, next - pos)
    header.offset += LENGTH_BYTES
    pos = next
  }
  return new Blob([bytes.subarray(0, pos)])
}

interface PlaneOptions {
  width: number
  height: number
  budget: number
  channels: number
  stream: (index: number) => ReadableStream<Uint8Array>
}

export async function writePlanes({
  width,
  height,
  budget,
  channels,
  stream,
}: PlaneOptions) {
  const table = new Uint8Array(LENGTH_BYTES * (height * channels + 1))
  const header = { view: new DataView(table.buffer), offset: LENGTH_BYTES }
  header.view.setUint16(0, COMPRESSION_RLE)
  const chunks: Blob[] = []
  let size = table.length
  for (let channel = 0; channel < channels; channel++) {
    const reader = stream(channel).getReader()
    try {
      while (true) {
        const { value, done } = await reader.read()
        if (done) break
        const part = encodeStrip(value, width, header)
        size += part.size
        if (size > budget) throw new ArtworkError("limit")
        chunks.push(part)
      }
    } finally {
      await reader.cancel().catch(() => {})
    }
  }
  return new Blob([table, ...chunks])
}
