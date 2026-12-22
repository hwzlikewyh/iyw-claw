"use client"

import { useLocale, useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { libraryFileSize, type LibraryFile } from "@/lib/knowledge-library"
import { LibraryFileStatus } from "./library-file-list"

export function FileDetailsDialog({
  file,
  onClose,
  onPoints,
  folderName,
}: {
  file: LibraryFile
  folderName?: string
  onClose: () => void
  onPoints: () => void
}) {
  const t = useTranslations("Library")
  const locale = useLocale()
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent className="max-w-xl rounded-lg p-5">
        <DialogHeader>
          <DialogTitle>{t("details")}</DialogTitle>
          <DialogDescription className="truncate">
            {file.fileName}
          </DialogDescription>
        </DialogHeader>
        <div className="grid gap-3 text-sm">
          <Detail label={t("fileName")} value={file.fileName} />
          <Detail
            label={t("size")}
            value={libraryFileSize(file.fileSize, locale)}
          />
          <Detail
            label={t("format")}
            value={file.fileExt?.toUpperCase() || "—"}
          />
          <Detail
            label={t("status")}
            value={file.docProcessMessage || <LibraryFileStatus file={file} />}
          />
          <Detail label={t("syncStatus")} value={file.syncMessage || "—"} />
          <Detail label={t("folder")} value={folderName || file.folderId} />
        </div>
        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            {t("close")}
          </Button>
          <Button onClick={onPoints}>{t("sliceManagement")}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function Detail({ label, value }: { label: string; value: React.ReactNode }) {
  return (
    <div className="flex justify-between gap-4 border-b border-border/50 pb-2">
      <span className="text-muted-foreground">{label}</span>
      <span className="max-w-[70%] break-words text-right">{value}</span>
    </div>
  )
}
