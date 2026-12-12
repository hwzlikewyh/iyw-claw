"use client"

import { type ReactNode, useEffect, useRef, useState } from "react"
import { invoke } from "@tauri-apps/api/core"
import { useTranslations } from "next-intl"
import { DialogContent, DialogTitle } from "@/components/ui/dialog"
import type { AppUpdateState } from "@/lib/updater"

const DOWNLOAD_PERCENT = 40
const VERIFY_PERCENT = 45
const INSTALL_PERCENT = 50
const PERCENT_PER_SECOND = 18
const MAX_FRAME_MS = 50

export function useDesktopUpdateProgress(
  state: AppUpdateState,
  desktop: boolean
) {
  const [value, setValue] = useState(0)
  const shown = useRef(0)
  const reported = useRef(-1)
  const identity = useRef<string | undefined>(undefined)
  const complete = state.status === "ready_to_restart"
  const reset = ["idle", "available", "error"].includes(state.status)
  const fraction = state.total
    ? Math.min(1, (state.downloaded ?? 0) / state.total)
    : 0
  const target = complete
    ? 100
    : state.status === "installing"
      ? INSTALL_PERCENT
      : state.status === "verifying"
        ? VERIFY_PERCENT
        : fraction * DOWNLOAD_PERCENT
  useEffect(() => {
    if (!desktop) return
    const release = state.releaseId ?? state.version
    if (reset || identity.current !== release) {
      shown.current = complete ? 100 : 0
      reported.current = -1
      identity.current = release
    }
    if (reset) return
    let frame = 0
    let last = performance.now()
    function advance(now: number) {
      const step =
        (Math.min(now - last, MAX_FRAME_MS) * PERCENT_PER_SECOND) / 1000
      last = now
      shown.current = Math.max(
        shown.current,
        Math.min(target, shown.current + step)
      )
      setValue(shown.current)
      const percent = Math.floor(shown.current)
      if (!complete && percent !== reported.current) {
        reported.current = percent
        void invoke("report_update_display", { percent }).catch((error) =>
          console.warn("[update] 无法同步进度显示", error)
        )
      }
      if (shown.current < target) frame = requestAnimationFrame(advance)
    }
    frame = requestAnimationFrame(advance)
    return () => cancelAnimationFrame(frame)
  }, [complete, target, desktop, reset, state.releaseId, state.version])
  return value
}

export function DesktopUpdateProgress({
  value,
  restart,
}: {
  value: number
  restart: ReactNode
}) {
  const t = useTranslations("SystemSettings")
  return (
    <DialogContent
      className="max-w-md gap-5 rounded-[18px] px-6 py-8 sm:px-8 dark:bg-[#191b21]"
      showCloseButton={false}
      aria-describedby={undefined}
    >
      <div className="flex items-baseline justify-between gap-4">
        <DialogTitle className="text-xl font-semibold">
          {t("updating")}
        </DialogTitle>
        <span className="flex shrink-0 items-baseline gap-0.5 text-4xl leading-none font-normal tabular-nums">
          {Math.floor(value)}
          <span className="text-base text-muted-foreground">%</span>
        </span>
      </div>
      <div
        role="progressbar"
        aria-label={t("updating")}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.floor(value)}
        className="h-2.5 overflow-hidden rounded-full bg-muted dark:bg-[#393d49]"
      >
        <div
          className="h-full rounded-full bg-[#526cc7] dark:bg-[#95adff]"
          style={{ width: value + "%" }}
        />
      </div>
      {value === 100 && restart}
    </DialogContent>
  )
}
