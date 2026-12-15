"use client"

import { useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { toErrorMessage } from "@/lib/app-error"
import { deleteBotGroupItem, type BotDeleteTarget } from "@/lib/bot-group-api"

export type BotDeleteSelection = BotDeleteTarget & { name: string }

export function BotDeleteDialog({
  item,
  onClose,
  onDeleted,
}: {
  item: BotDeleteSelection
  onClose: () => void
  onDeleted: () => void
}) {
  const t = useTranslations("BotGroups")
  const { lock, busy, error, confirm } = useDelete(item, onDeleted)
  return (
    <AlertDialog
      open
      onOpenChange={(open) => !open && !lock.current && onClose()}
    >
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>
            {t("deleteTitle", { name: item.name })}
          </AlertDialogTitle>
          <AlertDialogDescription>
            {t(
              item.kind === "profile"
                ? "deleteBotDescription"
                : item.kind === "group"
                  ? "deleteGroupDescription"
                  : "deleteTopicDescription"
            )}
          </AlertDialogDescription>
        </AlertDialogHeader>
        {error && (
          <p role="alert" className="text-sm text-destructive">
            {error}
          </p>
        )}
        <AlertDialogFooter>
          <AlertDialogCancel disabled={busy}>{t("cancel")}</AlertDialogCancel>
          <Button
            variant="destructive"
            disabled={busy}
            onClick={() => void confirm()}
          >
            {t(busy ? "deleting" : "deleteConfirm")}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}

function useDelete(item: BotDeleteSelection, onDeleted: () => void) {
  const t = useTranslations("BotGroups")
  const lock = useRef(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState("")

  async function confirm() {
    if (lock.current) return
    lock.current = true
    setBusy(true)
    setError("")
    const { name, ...target } = item
    try {
      const paused = await deleteBotGroupItem(target, name)
      if (paused) toast.success(t("pausedTasks", { count: paused }))
      onDeleted()
    } catch (cause) {
      const reason = toErrorMessage(cause)
      setError(
        reason.includes("BOT_DELETE_BUSY")
          ? t("deleteBusy")
          : reason.includes("BOT_DELETE_RENAMED")
            ? t("deleteRenamed")
            : reason
      )
    } finally {
      lock.current = false
      setBusy(false)
    }
  }

  return { lock, busy, error, confirm }
}
