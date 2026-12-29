"use client"

import { useEffect, useState } from "react"
import { ArrowUpCircle, Loader2, ShieldAlert } from "lucide-react"
import { useLocale, useTranslations } from "next-intl"
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogMedia,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { Button } from "@/components/ui/button"
import { normalizeAppUpdateError, type AppUpdateState } from "@/lib/updater"
import { DesktopUpdateProgress } from "@/components/layout/desktop-update-progress"
import { getUpdateErrorKey } from "@/components/layout/title-bar-update-model"
import {
  UpdateTaskActions,
  UpdateTaskStatus,
  UpdateRecoveryNotice,
  hasUpdateTaskStatus,
} from "@/components/layout/title-bar-update-tasks"
import type { UpdateContextValue } from "./update-provider"

interface RequiredUpdateGateProps {
  update: UpdateContextValue
}

function useDeadlineClock(state: AppUpdateState) {
  const [now, setNow] = useState(() => Date.now())

  useEffect(() => {
    if (state.updatePolicy !== "required" || !state.enforceAfter) return
    const deadline = Date.parse(state.enforceAfter)
    if (!Number.isFinite(deadline) || deadline <= now) return
    const timer = window.setTimeout(
      () => setNow(Date.now()),
      Math.min(deadline - now + 50, 60_000)
    )
    return () => window.clearTimeout(timer)
  }, [now, state.enforceAfter, state.updatePolicy])

  return now
}

function isEnforced(state: AppUpdateState, now: number) {
  if (state.updatePolicy !== "required" || !state.version) return false
  if (!state.enforceAfter) return true
  const deadline = Date.parse(state.enforceAfter)
  return !Number.isFinite(deadline) || deadline <= now
}

function GateDescription({
  state,
  deadline,
}: {
  state: AppUpdateState
  deadline: string | null
}) {
  const t = useTranslations("SystemSettings")
  if (state.status === "error" && state.error) {
    return t(
      getUpdateErrorKey(normalizeAppUpdateError(state.error).kind, "install")
    )
  }
  return deadline
    ? t("requiredUpdateDeadline", { time: deadline })
    : t("requiredUpdateHint")
}

function GateAction({ update }: RequiredUpdateGateProps) {
  const { state, startUpdate: onStart, restart: onRestart } = update
  const t = useTranslations("SystemSettings")
  const center = useTranslations("UpdateCenter")
  const installing = [
    "downloading",
    "verifying",
    "installing",
    "preparing_restart",
  ].includes(state.status)
  const checking = state.status === "checking"
  const restarting = state.status === "restarting"
  if (state.status === "waiting_for_tasks")
    return <UpdateTaskActions update={update} />
  if (state.status === "ready_to_restart") {
    return (
      <Button onClick={() => void onRestart()}>
        <ArrowUpCircle />
        {t("restartToUpdate")}
      </Button>
    )
  }
  if (checking || installing || restarting) {
    return (
      <Button disabled>
        <Loader2 className="animate-spin" />
        {checking
          ? t("checking")
          : installing
            ? state.status === "verifying"
              ? center("status.verifying")
              : t("updating")
            : t("restarting")}
      </Button>
    )
  }
  return (
    <Button disabled={update.isBusy} onClick={() => void onStart()}>
      <ArrowUpCircle />
      {state.status === "ready_to_install"
        ? t("installDownloadedUpdate")
        : state.status === "error"
          ? t("retryUpdate")
          : t("upgradeTo", { version: state.version ?? "" })}
    </Button>
  )
}

export function RequiredUpdateGate({ update }: RequiredUpdateGateProps) {
  const { state } = update
  const t = useTranslations("SystemSettings")
  const locale = useLocale()
  const now = useDeadlineClock(state)
  if (!isEnforced(state, now)) return null

  const busy = [
    "downloading",
    "verifying",
    "installing",
    "restarting",
    "preparing_restart",
    "waiting_for_tasks",
  ].includes(state.status)
  const deadlineMs = state.enforceAfter
    ? Date.parse(state.enforceAfter)
    : Number.NaN
  const deadline = Number.isFinite(deadlineMs)
    ? new Date(deadlineMs).toLocaleString(locale)
    : null

  return (
    <AlertDialog open onOpenChange={() => {}}>
      <AlertDialogContent
        className="max-h-[calc(100dvh-2rem)] overflow-y-auto"
        onEscapeKeyDown={(event) => event.preventDefault()}
      >
        <AlertDialogHeader>
          <AlertDialogMedia>
            {busy ? (
              <Loader2 className="animate-spin" />
            ) : (
              <ShieldAlert className="text-destructive" />
            )}
          </AlertDialogMedia>
          <AlertDialogTitle>{t("requiredUpdate")}</AlertDialogTitle>
          <AlertDialogDescription>
            <GateDescription state={state} deadline={deadline} />
          </AlertDialogDescription>
        </AlertDialogHeader>
        <DesktopUpdateProgress state={state} />
        {hasUpdateTaskStatus(update) && <UpdateTaskStatus update={update} />}
        {state.status === "error" && hasUpdateTaskStatus(update) && (
          <UpdateTaskActions update={update} />
        )}
        <UpdateRecoveryNotice update={update} />
        <AlertDialogFooter>
          <GateAction update={update} />
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  )
}
