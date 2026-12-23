import { downloadFilename } from "@/lib/download-filename"
import type { LibraryFile } from "@/lib/knowledge-library"
import { getShellTransport, isDesktop } from "@/lib/transport"
import { getIywClawToken, getIywClawWebBaseUrl } from "@/lib/transport/web-auth"
import { notifyWebUnauthorized } from "@/lib/transport/web-connection-store"

const DOWNLOAD_COMMAND = "knowledge_library_download"
const BLOB_URL_LIFETIME_MS = 30_000

export async function downloadLibraryFile(file: LibraryFile, scope: string) {
  const { fileUrl, tosUrl, fileSize } = file
  const input = { scope, fileUrl, tosUrl, fileSize }
  const extension = file.fileExt.trim().replace(/^\./, "")
  const suggestedName = downloadFilename(file.fileName, `file.${extension}`)
  if (isDesktop()) {
    const saved = await getShellTransport().call<boolean>(DOWNLOAD_COMMAND, {
      input,
      suggestedName,
    })
    return saved ? "saved" : "cancelled"
  }
  const response = await fetch(
    `${getIywClawWebBaseUrl()}/api/${DOWNLOAD_COMMAND}`,
    {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${getIywClawToken()}`,
      },
      body: JSON.stringify({ input }),
      redirect: "error",
    }
  )
  if (response.status === 401) notifyWebUnauthorized()
  if (!response.ok) {
    throw await response
      .json()
      .catch(() => new Error(`HTTP ${response.status}`))
  }
  const blob = await response.blob()
  if (
    blob.type !== "application/octet-stream" ||
    !blob.size ||
    (fileSize > 0 && fileSize !== blob.size)
  ) {
    throw new Error("Invalid file response")
  }
  startBrowserDownload(blob, suggestedName)
  return "started"
}

function startBrowserDownload(blob: Blob, filename: string) {
  const url = URL.createObjectURL(blob)
  const link = document.createElement("a")
  link.href = url
  link.download = filename
  document.body.appendChild(link)
  try {
    link.click()
  } finally {
    link.remove()
    window.setTimeout(() => URL.revokeObjectURL(url), BLOB_URL_LIFETIME_MS)
  }
}
