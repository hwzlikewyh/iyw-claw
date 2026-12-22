"use client"

import { useMemo, useState } from "react"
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
import {
  deleteLibraryFile,
  updateLibraryFile,
  type LibraryFile,
  type LibraryTarget,
} from "@/lib/knowledge-library"
import { knowledgeError } from "@/lib/cloud-knowledge"
import type { KnowledgeFolder } from "@/lib/cloud-knowledge"
import { LibraryPointsDialog } from "./library-points-dialog"
import { FileDetailsDialog } from "./library-file-details"
import type { LibraryFileAction } from "./library-file-menu"
export { FileDetailsDialog } from "./library-file-details"

interface MutationDialogProps {
  file: LibraryFile
  target: LibraryTarget
  transport: Parameters<typeof updateLibraryFile>[0]
  onClose: () => void
  onChanged: () => void
}

export function LibraryFileDialogs({
  action,
  file,
  target,
  folders,
  transport,
  onClose,
  onChanged,
  onOpenPoints,
}: {
  action: LibraryFileAction | null
  file: LibraryFile | null
  target: LibraryTarget
  folders: KnowledgeFolder[]
  transport: Parameters<typeof updateLibraryFile>[0]
  onClose: () => void
  onChanged: () => void
  onOpenPoints: () => void
}) {
  if (!action || !file) return null
  const dialogProps = { file, target, transport, onClose, onChanged }
  if (action === "points") return <LibraryPointsDialog {...dialogProps} />
  if (action === "details")
    return (
      <FileDetailsDialog
        file={file}
        folderName={target.folderName}
        onClose={onClose}
        onPoints={onOpenPoints}
      />
    )
  if (action === "rename") return <RenameDialog {...dialogProps} />
  if (action === "move")
    return <MoveDialog {...dialogProps} folders={folders} />
  if (action === "delete") return <DeleteDialog {...dialogProps} />
  return null
}

function RenameDialog({
  file,
  target,
  transport,
  onClose,
  onChanged,
}: MutationDialogProps) {
  const t = useTranslations("Library")
  const [name, setName] = useState(file.fileName)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState("")
  const save = async () => {
    const next = name.trim()
    if (!next || next === file.fileName) return onClose()
    setBusy(true)
    setError("")
    try {
      await updateLibraryFile(transport, {
        ...target,
        fileId: file.fileId,
        fileName: next,
      })
      onChanged()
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
          <DialogTitle>{t("rename")}</DialogTitle>
        </DialogHeader>
        <Input
          value={name}
          aria-label={t("fileName")}
          onChange={(event) => setName(event.target.value)}
          maxLength={180}
          autoFocus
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
          <Button
            onClick={() => void save()}
            disabled={busy || !name.trim() || name.trim() === file.fileName}
          >
            {busy && <Loader2 className="size-4 animate-spin" />}
            {t("save")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function MoveDialog({
  file,
  target,
  folders,
  transport,
  onClose,
  onChanged,
}: MutationDialogProps & { folders: KnowledgeFolder[] }) {
  const t = useTranslations("Library")
  const options = useMemo(() => flattenFolders(folders), [folders])
  const [folderId, setFolderId] = useState(file.folderId)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState("")
  const save = async () => {
    if (!folderId || folderId === file.folderId) return onClose()
    setBusy(true)
    setError("")
    try {
      await updateLibraryFile(transport, {
        ...target,
        fileId: file.fileId,
        destinationFolderId: folderId,
      })
      onChanged()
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
          <DialogTitle>{t("moveTo")}</DialogTitle>
          <DialogDescription className="truncate">
            {file.fileName}
          </DialogDescription>
        </DialogHeader>
        <select
          className="h-9 rounded-md border bg-background px-3 text-sm"
          aria-label={t("moveTo")}
          value={folderId}
          onChange={(event) => setFolderId(event.target.value)}
        >
          {options.map((option) => (
            <option key={option.id} value={option.id}>
              {option.label}
            </option>
          ))}
        </select>
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
        <DialogFooter>
          <Button variant="outline" onClick={onClose} disabled={busy}>
            {t("cancel")}
          </Button>
          <Button
            onClick={() => void save()}
            disabled={busy || !folderId || folderId === file.folderId}
          >
            {busy && <Loader2 className="size-4 animate-spin" />}
            {t("save")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function DeleteDialog({
  file,
  target,
  transport,
  onClose,
  onChanged,
}: MutationDialogProps) {
  const t = useTranslations("Library")
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState("")
  const remove = async () => {
    setBusy(true)
    setError("")
    try {
      await deleteLibraryFile(transport, {
        scope: target.scope,
        category: target.category,
        fileId: file.fileId,
      })
      onChanged()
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
          <DialogTitle>{t("delete")}</DialogTitle>
          <DialogDescription>
            {t("deleteConfirm", { name: file.fileName })}
          </DialogDescription>
        </DialogHeader>
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
        <DialogFooter>
          <Button variant="outline" onClick={onClose} disabled={busy}>
            {t("cancel")}
          </Button>
          <Button
            variant="destructive"
            onClick={() => void remove()}
            disabled={busy}
          >
            {busy && <Loader2 className="size-4 animate-spin" />}
            {t("delete")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function flattenFolders(
  folders: KnowledgeFolder[],
  level = 0
): { id: string; label: string }[] {
  return folders.flatMap((folder) => [
    { id: folder.folderId, label: `${"　".repeat(level)}${folder.folderName}` },
    ...flattenFolders(folder.children, level + 1),
  ])
}
