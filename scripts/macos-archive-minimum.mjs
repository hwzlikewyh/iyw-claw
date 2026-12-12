import { execFileSync } from "node:child_process"
import { fileURLToPath } from "node:url"

const ARCHIVE_TIMEOUT_MS = 20 * 60 * 1000
const MAX_OUTPUT_BYTES = 1024 * 1024

export function macOSArchiveMinimum(path, version) {
  const script = fileURLToPath(
    new URL("./macos-archive-minimum.py", import.meta.url)
  )
  return execFileSync(
    process.platform === "win32" ? "python" : "python3",
    [script, path, version],
    {
      encoding: "utf8",
      timeout: ARCHIVE_TIMEOUT_MS,
      maxBuffer: MAX_OUTPUT_BYTES,
    }
  ).trim()
}
