"use client"

import { useTranslations } from "next-intl"
import { Square } from "lucide-react"
import { isBusy, useAssistantStatus, type Activity } from "./task-status"
import { tones } from "./activity-mark"
import { cn } from "@/lib/utils"

export function TaskLine({
  activity,
  expand,
  stop,
}: {
  activity: Activity
  expand?: () => void
  stop?: () => void
}) {
  const t = useTranslations("WorkbenchApps")
  if (activity === "idle") return null
  return (
    <div
      className="flex min-h-8 shrink-0 items-center gap-2 px-4 py-1 text-xs"
      role="status"
    >
      <span
        className={cn(
          "flex items-center gap-1.5 before:size-1.5 before:rounded-full before:bg-current",
          tones[activity]
        )}
      >
        {t(activity === "failed" ? "failedTask" : activity)}
      </span>
      {expand && (
        <button
          type="button"
          onClick={expand}
          className="rounded-md px-1 py-1 text-primary hover:bg-primary/10"
        >
          {t("viewProcess")}
        </button>
      )}
      {stop && isBusy(activity) && (
        <button
          type="button"
          onClick={stop}
          className="ml-auto flex items-center gap-1 rounded-md px-1 py-1 text-muted-foreground hover:bg-accent"
        >
          <Square className="size-2 fill-current" />
          {t("stop")}
        </button>
      )}
    </div>
  )
}

export function AssistantLine({
  tabId,
  expand,
  stop,
}: {
  tabId: string
  expand?: () => void
  stop?: () => void
}) {
  return (
    <TaskLine
      activity={useAssistantStatus(tabId)}
      expand={expand}
      stop={stop}
    />
  )
}
