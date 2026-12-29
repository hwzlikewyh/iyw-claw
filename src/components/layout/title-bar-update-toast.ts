"use client"

import { useEffect } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import type { UpdateDetails } from "./title-bar-update-model"
import type { AppUpdateState } from "@/lib/updater"
import { useSilentAutoUpdate } from "@/hooks/use-silent-auto-update"
import { requestAppUpdateDialog } from "./sidebar-update-event"

const notified = new Set<string>()

interface UpdateOfferToastOptions {
  state: AppUpdateState
  details: UpdateDetails
  checkedUpdateAvailable: boolean
  open: boolean
}

export function useUpdateOfferToast({
  state,
  details,
  checkedUpdateAvailable,
  open,
}: UpdateOfferToastOptions) {
  const t = useTranslations("SystemSettings")
  const silent = useSilentAutoUpdate()
  const ready = state.status === "ready_to_install"
  const version =
    state.status === "available" || ready
      ? state.version
      : checkedUpdateAvailable
        ? details.availableUpdate?.version
        : null
  const release = state.releaseId ?? version
  useEffect(() => {
    if (!release || !version || silent || state.updatePolicy === "required")
      return
    const id = "app-update-" + release
    if (open) {
      notified.add(id)
      toast.dismiss(id)
      return
    }
    if (notified.has(id)) return
    // 后台检查可能紧接着进入预下载，只提示最终稳定状态一次。
    const timer = window.setTimeout(() => {
      notified.add(id)
      const notify = ready ? toast.success : toast.info
      notify(
        ready ? t("updateDownloadedHint") : t("foundUpdate", { version }),
        {
          id,
          action: { label: t("viewUpdate"), onClick: requestAppUpdateDialog },
        }
      )
    }, 500)
    return () => window.clearTimeout(timer)
  }, [open, ready, release, silent, state.updatePolicy, t, version])
}
