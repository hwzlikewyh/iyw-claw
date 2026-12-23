"use client"

import { useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { extractAppCommandError } from "@/lib/app-error"
import { knowledgeError } from "@/lib/cloud-knowledge"
import {
  refreshLibraryFiles,
  type LibraryFile,
  type LibraryTarget,
} from "@/lib/knowledge-library"
import { downloadLibraryFile } from "@/lib/knowledge-library-download"
import type { Transport } from "@/lib/transport"
import type { LibraryFileAction } from "./library-file-menu"

export function useLibraryFileActions(
  transport: Transport,
  target: LibraryTarget,
  reload: () => void
) {
  const t = useTranslations("Library")
  const [fileAction, setFileAction] = useState<LibraryFileAction | null>(null)
  const [selectedFile, setSelectedFile] = useState<LibraryFile | null>(null)
  const download = useLibraryDownload(target.scope)
  const handleFileAction = (action: LibraryFileAction, file: LibraryFile) => {
    if (action === "download") return void download(file)
    if (action === "refresh") {
      const id = toast.loading(t("refreshingStatus"))
      void refreshLibraryFiles(transport, {
        scope: target.scope,
        category: target.category,
        fileIds: [file.fileId],
        forceRefresh: true,
      })
        .then(({ list }) => {
          if (list.some((item) => item.fileId === file.fileId))
            toast.success(t("statusRefreshed"), { id })
          else toast.error(t("statusRefreshFailed"), { id })
          reload()
        })
        .catch((reason) => toast.error(knowledgeError(reason), { id }))
      return
    }
    setSelectedFile(file)
    setFileAction(action)
  }
  return { fileAction, selectedFile, setFileAction, handleFileAction }
}

function useLibraryDownload(scope: string) {
  const t = useTranslations("Library")
  const pending = useRef(new Set<string>())
  return async (file: LibraryFile) => {
    if (pending.current.has(file.fileId)) return
    pending.current.add(file.fileId)
    const id = toast.loading(t("downloading"), { description: file.fileName })
    try {
      const result = await downloadLibraryFile(file, scope)
      if (result === "cancelled") {
        toast.dismiss(id)
        return
      }
      toast.success(t(result === "saved" ? "fileSaved" : "downloadStarted"), {
        id,
        description: file.fileName,
      })
    } catch (error) {
      const detail = extractAppCommandError(error)
      console.warn("[knowledge] download failed", { code: detail?.code })
      toast.error(t("downloadFailed"), {
        id,
        description: detail?.message ?? t("downloadRetry"),
      })
    } finally {
      pending.current.delete(file.fileId)
    }
  }
}
