"use client"

import { ArrowUpCircle, Loader2 } from "lucide-react"
import { useTranslations } from "next-intl"
import { useAppUpdate } from "@/components/providers/update-provider"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { requestAppUpdateDialog } from "./sidebar-update-event"
import { downloadPercent } from "./desktop-update-progress"

export function StatusBarUpdate() {
  const t = useTranslations("SystemSettings")
  const center = useTranslations("UpdateCenter")
  const update = useAppUpdate()
  const visible = useBrandVisibility()
  if (!update || !visible("updates")) return null
  const { state, isUpdating, restartCountdown, isRestarting } = update
  if (
    restartCountdown !== null ||
    state.status === "restarting" ||
    isRestarting
  )
    return (
      <span role="status">
        {restartCountdown && restartCountdown > 0
          ? t("restartingIn", { seconds: restartCountdown })
          : t("restarting")}
      </span>
    )
  const percent = downloadPercent(state)
  const label = {
    available: state.version
      ? t("foundUpdate", { version: state.version })
      : "",
    ready_to_install: center("status.downloaded"),
    ready_to_restart: center("status.restart"),
    waiting_for_tasks: center("status.waiting"),
    verifying: center("status.verifying"),
    downloading:
      t("downloading") + (percent === undefined ? "" : " " + percent + "%"),
    installing: t("updating"),
    preparing_restart: t("restarting"),
    error: state.version ? center("status.failed") : "",
    idle: "",
    checking: "",
  }[state.status]
  if (!label) return null
  return (
    <button
      type="button"
      onClick={requestAppUpdateDialog}
      title={center("title")}
      className="flex items-center gap-1.5 text-primary hover:text-primary/80"
    >
      {isUpdating ? (
        <Loader2 className="size-3.5 animate-spin" />
      ) : (
        <ArrowUpCircle className="size-3.5" />
      )}
      {label}
    </button>
  )
}
