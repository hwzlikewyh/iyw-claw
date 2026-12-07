import { downloadFilename } from "@/lib/download-filename"
import type { ShareCandidate } from "./types"

export function shareFilename(candidate: ShareCandidate): string {
  let sourceName = candidate.file?.name || candidate.path || ""
  if (!sourceName && candidate.uri && /^https?:\/\//i.test(candidate.uri)) {
    const pathname = new URL(candidate.uri).pathname
    try {
      sourceName = decodeURIComponent(pathname)
    } catch {
      sourceName = pathname
    }
  }
  return downloadFilename(candidate.name, sourceName)
}
