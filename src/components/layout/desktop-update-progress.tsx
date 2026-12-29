"use client"

import { useTranslations } from "next-intl"
import type { AppUpdateState } from "@/lib/updater"

export function downloadPercent(state: AppUpdateState) {
  if (state.status !== "downloading" || !state.total || state.total <= 0)
    return undefined
  return Math.max(
    0,
    Math.min(100, Math.floor(((state.downloaded ?? 0) / state.total) * 100))
  )
}

export function DesktopUpdateProgress({ state }: { state: AppUpdateState }) {
  const t = useTranslations("UpdateCenter")
  const percent = downloadPercent(state)
  if (state.status !== "downloading") return null
  return (
    <div className="mt-2 flex items-center gap-3 text-xs tabular-nums text-muted-foreground">
      <div
        role="progressbar"
        aria-label={t("status.downloading")}
        aria-valuenow={percent}
        className="h-1.5 flex-1 overflow-hidden rounded-full bg-muted"
      >
        <div
          className={
            percent === undefined
              ? "h-full animate-pulse bg-primary/40"
              : "h-full rounded-full bg-primary motion-safe:transition-[width]"
          }
          style={percent === undefined ? undefined : { width: percent + "%" }}
        />
      </div>
      {percent !== undefined && <span>{percent}%</span>}
    </div>
  )
}
