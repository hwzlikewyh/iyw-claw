"use client"

import { Check, CircleAlert, Square } from "lucide-react"
import { useTranslations } from "next-intl"
import { cn } from "@/lib/utils"
import type { Activity } from "./task-status"

export const tones: Record<Activity, string> = {
  idle: "",
  running: "text-blue-700 dark:text-blue-300",
  waiting: "text-amber-800 dark:text-amber-300",
  failed: "text-red-700 dark:text-red-300",
  stopped: "text-muted-foreground",
  completed: "text-emerald-700 dark:text-emerald-300",
}

export function ActivityMark({
  status,
  compact,
}: {
  status: Activity
  compact?: boolean
}) {
  const t = useTranslations("WorkbenchApps")
  if (status === "idle") return null
  const Icon =
    status === "completed" ? Check : status === "stopped" ? Square : CircleAlert
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center gap-1 text-xs font-medium whitespace-nowrap",
        compact &&
          "max-[610px]:text-[11px] max-[610px]:[&>[aria-hidden]]:hidden",
        tones[status]
      )}
    >
      {status === "running" ? (
        <span
          aria-hidden
          className="flex h-3.5 w-3 items-center justify-center gap-[2px] [&>i]:w-[2px] [&>i]:rounded-full [&>i]:bg-current motion-safe:[&>i]:animate-pulse"
        >
          <i className="h-[7px]" />
          <i className="h-3 [animation-delay:-0.5s]" />
          <i className="h-[9px] [animation-delay:-1s]" />
        </span>
      ) : (
        <Icon className="size-3.5" aria-hidden />
      )}
      <span
        className={
          compact ? "max-[610px]:max-w-[13vw] max-[610px]:truncate" : undefined
        }
      >
        {t(status === "failed" ? "failedTask" : status)}
      </span>
    </span>
  )
}
