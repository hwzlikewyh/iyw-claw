"use client"

import { useState } from "react"
import { Loader2 } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { knowledgeError } from "@/lib/cloud-knowledge"
import {
  createLibraryFolder,
  type LibraryTarget,
} from "@/lib/knowledge-library"

export interface FolderCreateParent {
  folderId: string
  folderName: string
}

export function LibraryCreateFolderDialog({
  transport,
  target,
  parent,
  onClose,
  onCreated,
}: {
  transport: Parameters<typeof createLibraryFolder>[0]
  target: Pick<LibraryTarget, "scope" | "category">
  parent: FolderCreateParent
  onClose: () => void
  onCreated: (folderId: string) => void
}) {
  const t = useTranslations("Library")
  const [name, setName] = useState("")
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState("")
  const create = async () => {
    const next = name.trim()
    if (!next) return
    setBusy(true)
    setError("")
    try {
      const folder = await createLibraryFolder(transport, {
        scope: target.scope,
        category: target.category,
        parentId: parent.folderId,
        folderName: next,
      })
      onCreated(folder.folderId)
      onClose()
    } catch (reason) {
      setError(knowledgeError(reason))
    } finally {
      setBusy(false)
    }
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) onClose()
      }}
    >
      <DialogContent className="max-w-md rounded-lg p-5">
        <DialogHeader>
          <DialogTitle>{t("newFolder")}</DialogTitle>
          <DialogDescription className="truncate">
            {t("newFolderLocation", { name: parent.folderName })}
          </DialogDescription>
        </DialogHeader>
        <Input
          value={name}
          aria-label={t("folderName")}
          placeholder={t("folderName")}
          onChange={(event) => setName(event.target.value)}
          maxLength={100}
          autoFocus
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault()
              void create()
            }
          }}
        />
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
        <DialogFooter>
          <Button variant="outline" onClick={onClose} disabled={busy}>
            {t("cancel")}
          </Button>
          <Button onClick={() => void create()} disabled={busy || !name.trim()}>
            {busy && <Loader2 className="size-4 animate-spin" />}
            {t("create")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
