"use client"

import { useId } from "react"
import { Clock3, Loader2, RotateCcw } from "lucide-react"
import { useTranslations } from "next-intl"

import type { UpdateContextValue } from "@/components/providers/update-provider"
import { Button } from "@/components/ui/button"
import { normalizeAppUpdateError, usesTauriUpdater } from "@/lib/updater"

const BLOCKER_KEYS = {
  agent_operation_active: "updateTasks.agentActive",
  automation_active: "updateTasks.automationActive",
  voice_active: "updateTasks.voiceActive",
  terminal_open: "updateTasks.terminalOpen",
  interaction_pending: "updateTasks.interactionPending",
  unrecoverable_task: "updateTasks.unrecoverable",
  pause_timeout: "updateTasks.pauseTimeout",
  recovery_pending: "updateTasks.recoveryPending",
} as const

function getBlockerReason(error: string | undefined) {
  return error?.split("update_blocked:")[1]?.trim()
}

export function UpdateTaskStatus({ update }: { update: UpdateContextValue }) {
  const t = useTranslations("SystemSettings")
  const { state } = update
  if (state.status === "preparing_restart") {
    return (
      <p
        role="status"
        className="flex items-center gap-2 text-sm text-muted-foreground"
      >
        <Loader2 className="size-4 animate-spin" />
        {t("updateTasks.saving")}
      </p>
    )
  }
  const waiting = state.status === "waiting_for_tasks"
  const reason = waiting ? state.blockedReason : getBlockerReason(state.error)
  const key =
    reason && reason in BLOCKER_KEYS
      ? BLOCKER_KEYS[reason as keyof typeof BLOCKER_KEYS]
      : undefined
  return (
    <div role="status" className="space-y-1 text-sm text-muted-foreground">
      <p>
        {waiting
          ? t("updateTasks.waiting")
          : t(key ?? "updateErrors.tasksActive")}
      </p>
      {waiting && key ? <p>{t(key)}</p> : null}
    </div>
  )
}

export function hasUpdateTaskStatus(update: UpdateContextValue) {
  const { state } = update
  return (
    state.status === "waiting_for_tasks" ||
    state.status === "preparing_restart" ||
    (state.status === "error" &&
      normalizeAppUpdateError(state.error).kind === "tasks_active")
  )
}

interface TaskActionProps {
  update: UpdateContextValue
  onLater?: () => void
}

function TaskButtons({
  update,
  onLater,
  hintId,
}: TaskActionProps & { hintId: string }) {
  const t = useTranslations("SystemSettings")
  const center = useTranslations("UpdateCenter")
  const waiting = update.state.status === "waiting_for_tasks"
  return (
    <div
      className={
        onLater
          ? "grid grid-cols-1 gap-2 [&>button]:h-auto [&>button]:min-h-9 [&>button]:rounded-lg [&>button]:whitespace-normal"
          : "flex flex-wrap justify-end gap-2"
      }
    >
      <Button
        variant={onLater ? "default" : "outline"}
        disabled={!waiting && Boolean(update.state.recoveringTasks)}
        onClick={() =>
          void update.startUpdate(waiting ? "cancel_waiting" : "after_tasks")
        }
      >
        {!waiting && <Clock3 />}
        {t(waiting ? "updateTasks.cancel" : "updateTasks.afterTasks")}
      </Button>
      <Button
        variant={onLater ? "destructive" : "outline"}
        aria-describedby={hintId}
        onClick={() => void update.startUpdate("force_resume")}
      >
        <RotateCcw />
        {t("updateTasks.force")}
      </Button>
      {onLater && (
        <Button variant="ghost" onClick={onLater}>
          {center("later")}
        </Button>
      )}
    </div>
  )
}

export function UpdateTaskActions(props: TaskActionProps) {
  const t = useTranslations("SystemSettings")
  const hintId = useId()
  const { update } = props
  if (!usesTauriUpdater()) return null
  const { state } = update
  const waiting = state.status === "waiting_for_tasks"
  const available = ["ready_to_install", "available", "error"].includes(
    state.status
  )
  if (!state.version || (!waiting && !available)) return null
  if (update.isBusy && !state.recoveringTasks) return null
  return (
    <div className="w-full space-y-2">
      <p id={hintId} className="text-sm text-muted-foreground">
        {t("updateTasks.forceHint")}
      </p>
      <TaskButtons {...props} hintId={hintId} />
    </div>
  )
}

export function UpdateRecoveryNotice({
  update,
}: {
  update: UpdateContextValue
}) {
  const t = useTranslations("SystemSettings")
  if (!update.state.recoveryError || !usesTauriUpdater()) return null
  return (
    <div role="alert" className="space-y-2 text-sm text-destructive">
      <p>{t("updateTasks.recoveryFailed")}</p>
      <details>
        <summary>{t("updateTasks.details")}</summary>
        <p className="break-words">{update.state.recoveryError}</p>
      </details>
      <Button
        variant="outline"
        disabled={update.isBusy}
        onClick={() => void update.startUpdate("retry_recovery")}
      >
        {t("updateTasks.retryRecovery")}
      </Button>
    </div>
  )
}
