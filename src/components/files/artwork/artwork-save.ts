import { isDesktop } from "@/lib/transport"
import { ArtworkError, readArtwork } from "./artwork-source"

const LINK_EXPIRY_MS = 1000
const MAX_SOURCE_BYTES = 32 * 1024 * 1024

export function dataUrl(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(String(reader.result))
    reader.onerror = () => reject(new ArtworkError("invalid"))
    reader.readAsDataURL(blob)
  })
}

export async function saveArtwork(blob: Blob, filename: string) {
  if (isDesktop()) {
    const { save } = await import("@tauri-apps/plugin-dialog")
    const { invoke } = await import("@tauri-apps/api/core")
    const ext = filename.split(".").pop()!
    const path = await save({
      defaultPath: filename,
      filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
    })
    if (!path) return false
    const dataBase64 = (await dataUrl(blob)).split(",")[1]
    await invoke("save_binary_file", { path, dataBase64 })
    return true
  }
  const link = document.createElement("a")
  const url = URL.createObjectURL(blob)
  link.href = url
  link.download = filename
  document.body.appendChild(link)
  try {
    link.click()
    return true
  } finally {
    link.remove()
    window.setTimeout(() => URL.revokeObjectURL(url), LINK_EXPIRY_MS)
  }
}

export async function readRaster(
  url: string,
  kind: "layer" | "gif",
  signal: AbortSignal
) {
  try {
    return await readArtwork(url, kind, signal)
  } catch (error) {
    if (
      signal.aborted ||
      !(error instanceof ArtworkError) ||
      error.reason !== "network" ||
      !url.startsWith("https://")
    )
      throw error
    const { fetchRemoteImageBlob } =
      await import("@/components/image-editor/remote-image-source")
    const blob = await fetchRemoteImageBlob(url).catch(() => {
      throw error
    })
    if (signal.aborted) throw new ArtworkError("invalid")
    if (blob.size > MAX_SOURCE_BYTES) throw new ArtworkError("limit")
    return blob.arrayBuffer()
  }
}
