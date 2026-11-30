"use client"

import { useEffect, useId, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"

export function usePluginCloseConfirmation(
  close: (id: string, force?: boolean) => Promise<boolean>
) {
  const [target, setTarget] = useState<{ id: string; force: boolean } | null>(
    null
  )
  const [busy, setBusy] = useState(false)
  const running = useRef(false)
  const ref = useRef<HTMLDialogElement>(null)
  const title = useId()
  const t = useTranslations("PluginPanels")
  const common = useTranslations("Folder.common")
  useEffect(() => {
    if (target && !ref.current?.open) ref.current?.showModal()
  }, [target])

  async function confirm() {
    if (!target || running.current) return
    running.current = true
    setBusy(true)
    try {
      if (await close(target.id, target.force)) setTarget(null)
      else if (!target.force) setTarget({ ...target, force: true })
      else toast.error(t("closeFailed"))
    } catch {
      toast.error(t("closeFailed"))
    } finally {
      running.current = false
      setBusy(false)
    }
  }

  const dialog = target && (
    <dialog
      ref={ref}
      aria-labelledby={title}
      className="fixed inset-0 m-auto box-border max-h-[calc(100dvh-1rem)] w-[calc(100%-1rem)] max-w-sm overflow-auto rounded-lg border bg-background p-4 text-foreground shadow-lg backdrop:bg-black/40"
      onCancel={(event) => {
        event.preventDefault()
        event.stopPropagation()
        if (!running.current) setTarget(null)
      }}
    >
      <p
        id={title}
        className="text-sm leading-relaxed [overflow-wrap:anywhere]"
      >
        {t(target.force ? "forceCloseConfirm" : "closeConfirm")}
      </p>
      <div className="mt-4 flex flex-wrap justify-end gap-2">
        <Button
          autoFocus
          size="sm"
          variant="outline"
          disabled={busy}
          onClick={() => setTarget(null)}
        >
          {common("cancel")}
        </Button>
        <Button
          size="sm"
          variant="destructive"
          disabled={busy}
          onClick={() => void confirm()}
        >
          {common("close")}
        </Button>
      </div>
    </dialog>
  )
  return {
    dialog,
    closing: target?.id,
    request: (id: string) =>
      setTarget((previous) => previous ?? { id, force: false }),
  }
}
