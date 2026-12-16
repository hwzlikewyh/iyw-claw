export type ArtworkFormat = "ai" | "psd" | "svg" | "gif"
export type BinaryPreviewKind =
  | "pdf"
  | "video"
  | "audio"
  | "model"
  | ArtworkFormat

export function artworkFormat(path?: string | null): ArtworkFormat | null {
  if (!path) return null
  let name = /\.(ai|psd|svg|gif)$/i.test(path) ? path : path.split(/[?#]/)[0]
  if (/^https?:\/\//i.test(path)) {
    try {
      name = decodeURIComponent(new URL(path).pathname)
    } catch {
      return null
    }
  }
  const extension = name.match(/\.(ai|psd|svg|gif)$/i)?.[1].toLowerCase()
  return extension === "ai" ||
    extension === "psd" ||
    extension === "svg" ||
    extension === "gif"
    ? extension
    : null
}

export function binaryPreviewKind(
  path: string | null | undefined
): BinaryPreviewKind | null {
  if (!path) return null
  const artwork = artworkFormat(path)
  if (artwork) return artwork
  const extension = path.split(/[?#]/)[0].split(".").pop()?.toLowerCase()
  if (extension === "pdf") return "pdf"
  if (extension === "glb" || extension === "gltf") return "model"
  if (["mp4", "webm", "mov", "m4v", "ogv", "mkv"].includes(extension ?? ""))
    return "video"
  if (
    ["mp3", "wav", "ogg", "m4a", "aac", "flac", "opus"].includes(
      extension ?? ""
    )
  )
    return "audio"
  return null
}
