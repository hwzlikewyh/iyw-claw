import type { PreviewLayer } from "./layer-panel"

export interface ArtworkSource {
  layers: PreviewLayer[]
  size?: string
  compositeOnly?: boolean
  reconstructed?: boolean
  truncated?: boolean
  render: (overrides: ReadonlySet<string>) => Blob | Promise<Blob>
  dispose?: () => void
}

export type ArtworkKind = "svg" | "psd"

const MIB = 1024 * 1024
const FILE_LIMITS = {
  svg: 20 * MIB,
  psd: 256 * MIB,
  gif: 20 * MIB,
  layer: 32 * MIB,
}
const READ_TIMEOUT_MS = 60_000

export class ArtworkError extends Error {
  constructor(
    readonly reason: "limit" | "invalid" | "network" | "psdError" | "psdMode"
  ) {
    super(reason)
  }
}

export async function readArtwork(
  src: string,
  kind: keyof typeof FILE_LIMITS,
  signal: AbortSignal
): Promise<ArrayBuffer> {
  const controller = new AbortController()
  const cancel = () => controller.abort()
  if (signal.aborted) cancel()
  signal.addEventListener("abort", cancel, { once: true })
  const timer = window.setTimeout(cancel, READ_TIMEOUT_MS)
  try {
    const response = await fetch(src, {
      credentials: "same-origin",
      referrerPolicy: "no-referrer",
      signal: controller.signal,
    })
    if (!response.ok || !response.body) throw new ArtworkError("network")
    return await readBounded(
      response.body,
      FILE_LIMITS[kind],
      Number(response.headers.get("content-length"))
    )
  } catch (error) {
    if (error instanceof ArtworkError) throw error
    throw new ArtworkError("network")
  } finally {
    window.clearTimeout(timer)
    signal.removeEventListener("abort", cancel)
    controller.abort()
  }
}

async function readBounded(
  stream: ReadableStream<Uint8Array>,
  limit: number,
  size: number
) {
  if (size > limit) throw new ArtworkError("limit")
  const reader = stream.getReader()
  const chunks: Uint8Array[] = []
  const buffer =
    Number.isSafeInteger(size) && size > 0 ? new Uint8Array(size) : null
  let bytes = 0
  try {
    while (true) {
      const { value, done } = await reader.read()
      if (done) break
      if (bytes + value.byteLength > limit) throw new ArtworkError("limit")
      if (buffer && bytes + value.byteLength <= buffer.length)
        buffer.set(value, bytes)
      else chunks.push(value)
      bytes += value.byteLength
    }
  } finally {
    reader.releaseLock()
  }
  return joinChunks(buffer, chunks, bytes)
}

function joinChunks(
  buffer: Uint8Array<ArrayBuffer> | null,
  chunks: Uint8Array[],
  bytes: number
) {
  if (!bytes) throw new ArtworkError("invalid")
  if (buffer && !chunks.length)
    return bytes === buffer.length
      ? buffer.buffer
      : buffer.buffer.slice(0, bytes)
  const data = new Uint8Array(bytes)
  const offsetStart =
    bytes - chunks.reduce((total, chunk) => total + chunk.byteLength, 0)
  if (buffer) data.set(buffer.subarray(0, offsetStart))
  let offset = offsetStart
  for (const chunk of chunks) {
    data.set(chunk, offset)
    offset += chunk.byteLength
  }
  return data.buffer
}
