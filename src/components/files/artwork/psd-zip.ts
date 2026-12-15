import { ArtworkError } from "./artwork-source"
import { PsdReader } from "./psd-reader"

// 可容纳 8192² 的 16 位 CMYK 加透明通道。分块驱动解压，避免完整展开合成图。
const ZIP_LIMIT = 640 * 1024 * 1024
const CHUNK_BYTES = 8 * 1024

function compressedStream(data: PsdReader) {
  return new ReadableStream<Uint8Array<ArrayBuffer>>({
    pull(controller) {
      if (!data.remaining) return controller.close()
      const length = Math.min(data.remaining, CHUNK_BYTES)
      controller.enqueue(data.take(length).slice())
    },
  })
}

export function openPsdZip(
  data: PsdReader,
  expected: number,
  signal: AbortSignal
) {
  if (expected > ZIP_LIMIT) throw new ArtworkError("limit")
  const reader = compressedStream(data)
    .pipeThrough(new DecompressionStream("deflate"), { signal })
    .getReader()
  let remaining = expected
  let chunk = new PsdReader(new Uint8Array())
  return {
    async readRow(row: Uint8Array) {
      if (signal.aborted) throw new ArtworkError("invalid")
      let offset = 0
      while (offset < row.length) {
        if (!chunk.remaining) {
          const { done, value } = await reader.read()
          if (done) throw new ArtworkError("psdError")
          if (value.length > remaining) throw new ArtworkError("limit")
          remaining -= value.length
          chunk = new PsdReader(value)
        }
        const count = Math.min(row.length - offset, chunk.remaining)
        row.set(chunk.take(count), offset)
        offset += count
      }
    },
    async finish() {
      if (remaining || chunk.remaining || !(await reader.read()).done)
        throw new ArtworkError("psdError")
    },
    close() {
      void reader.cancel().catch(() => {})
    },
  }
}
