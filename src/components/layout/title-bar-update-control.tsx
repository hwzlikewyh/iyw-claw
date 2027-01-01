"use client"

import { useCallback, useEffect, useRef, useState } from "react"
import { ArrowUpCircle, Loader2 } from "lucide-react"
import { useTranslations } from "next-intl"

import {
  type UpdateContextValue,
  useAppUpdate,
} from "@/components/providers/update-provider"
import { Button } from "@/components/ui/button"
import { Dialog, DialogTrigger } from "@/components/ui/dialog"
import {
  ACTIVE_UPDATE_STATUSES,
  hasFreshCheck,
  loadUpdateDetails,
  detailsFromCheck,
  type UpdateDetails,
} from "@/components/layout/title-bar-update-model"
import { TitleBarUpdateDialog } from "@/components/layout/title-bar-update-dialog"
import { useUpdateOfferToast } from "@/components/layout/title-bar-update-toast"
import { INVENTORY_TTL_MS } from "./update-center/model"
import {
  type AppUpdateErrorKind,
  type AppUpdateState,
  checkAppUpdate,
  normalizeAppUpdateError,
  usesTauriUpdater,
} from "@/lib/updater"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { onTransportChange } from "@/lib/transport"
import { cn } from "@/lib/utils"
import { OPEN_APP_UPDATE_EVENT } from "./sidebar-update-event"
import { usePluginUpdateCount } from "./plugin-presentation"

const BADGE_STATUSES = new Set<AppUpdateState["status"]>([
  "available",
  "downloading",
  "verifying",
  "ready_to_install",
  "waiting_for_tasks",
  "preparing_restart",
  "installing",
  "ready_to_restart",
])

function useUpdateDetails(open: boolean) {
  const checkAppliedRef = useRef(false)
  const [details, setDetails] = useState<UpdateDetails>({
    currentVersion: "",
    canInstall: usesTauriUpdater(),
    checked: false,
    checkedSeq: null,
    liveProgress: usesTauriUpdater(),
    loaded: false,
    availableUpdate: null,
  })

  useEffect(() => {
    if (!open) return
    let cancelled = false
    checkAppliedRef.current = false
    void loadUpdateDetails().then((next) => {
      if (!cancelled && !checkAppliedRef.current) setDetails(next)
    })
    return () => {
      cancelled = true
    }
  }, [open])

  const applyCheckDetails = useCallback((next: UpdateDetails) => {
    checkAppliedRef.current = true
    setDetails(next)
  }, [])

  return { details, applyCheckDetails }
}

function useManualUpdateCheck(
  update: UpdateContextValue,
  setDetails: (details: UpdateDetails) => void
) {
  const checkingRef = useRef(false)
  const [checking, setChecking] = useState(false)
  const [failure, setFailure] = useState<{
    seq: number
    kind: AppUpdateErrorKind
  } | null>(null)
  const { status, seq } = update.state
  const checkErrorKind =
    failure && (failure.seq === seq || status === "error") ? failure.kind : null

  const runCheck = useCallback(async () => {
    if (
      checkingRef.current ||
      update.isBusy ||
      status === "waiting_for_tasks" ||
      status === "ready_to_restart"
    )
      return
    checkingRef.current = true
    setChecking(true)
    setFailure(null)
    try {
      const result = await checkAppUpdate()
      setDetails(detailsFromCheck(result, seq))
    } catch (error) {
      const { kind } = normalizeAppUpdateError(error)
      setFailure({ seq, kind })
      console.warn("[TitleBarUpdate] check failed:", error)
    } finally {
      checkingRef.current = false
      setChecking(false)
    }
  }, [setDetails, update.isBusy, seq, status])

  return { checking, checkErrorKind, runCheck }
}

function useCheckOnOpen(
  open: boolean,
  update: UpdateContextValue,
  details: UpdateDetails,
  runCheck: () => Promise<void>
) {
  const attemptedRef = useRef(false)
  useEffect(() => {
    if (!open) {
      attemptedRef.current = false
      return
    }
    const legacyServerReady =
      !usesTauriUpdater() && details.loaded && !details.liveProgress
    const ready = update.hydrated || legacyServerReady
    if (!ready || attemptedRef.current) return
    attemptedRef.current = true
    const last = Date.parse(update.state.lastCheckedAt ?? "")
    const age = Date.now() - last
    if (usesTauriUpdater() && age >= 0 && age < INVENTORY_TTL_MS) return
    if (update.state.status === "idle") void runCheck()
  }, [
    details,
    open,
    runCheck,
    update.hydrated,
    update.state.status,
    update.state.lastCheckedAt,
  ])
}

interface ControlProps {
  update: UpdateContextValue
  mobile: boolean
}

function isControlActive(update: UpdateContextValue, checking: boolean) {
  return (
    update.isRestarting ||
    checking ||
    ACTIVE_UPDATE_STATUSES.has(update.state.status)
  )
}

function UpdateTriggerIcon({
  active,
  mobile,
}: {
  active: boolean
  mobile: boolean
}) {
  const Icon = active ? Loader2 : ArrowUpCircle
  return (
    <Icon
      aria-hidden="true"
      className={cn(active && "animate-spin", mobile ? "size-4" : "size-3.5")}
    />
  )
}

function TitleBarUpdateControlInner({ update, mobile }: ControlProps) {
  const t = useTranslations("SystemSettings")
  const center = useTranslations("UpdateCenter")
  const [open, setOpen] = useState(false)
  useEffect(() => onTransportChange(() => setOpen(false)), [])
  useEffect(() => {
    const handleOpen = () => setOpen(true)
    window.addEventListener(OPEN_APP_UPDATE_EVENT, handleOpen)
    return () => window.removeEventListener(OPEN_APP_UPDATE_EVENT, handleOpen)
  }, [])
  const { details, applyCheckDetails } = useUpdateDetails(open)
  const manualCheck = useManualUpdateCheck(update, applyCheckDetails)
  useCheckOnOpen(open, update, details, manualCheck.runCheck)
  const active = isControlActive(update, manualCheck.checking)
  const checkedUpdateAvailable =
    hasFreshCheck(update.state, details) &&
    !manualCheck.checkErrorKind &&
    Boolean(details.availableUpdate)
  useUpdateOfferToast({
    state: update.state,
    details,
    checkedUpdateAvailable,
    open,
  })
  const appBadge =
    BADGE_STATUSES.has(update.state.status) || checkedUpdateAvailable
  const pluginCount = usePluginUpdateCount()
  const visible = useBrandVisibility()
  const pluginBadge = visible("skills") && pluginCount > 0
  const dialog = { details, ...manualCheck }
  const targetVersion = appBadge
    ? (update.state.version ?? details.availableUpdate?.version)
    : null
  const appLabel = targetVersion
    ? t("foundUpdate", { version: targetVersion })
    : center("title")
  const label = pluginBadge
    ? `${appLabel} · ${center("pluginUpdates", { count: pluginCount })}`
    : appLabel

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button
          variant="ghost"
          size="icon"
          className={cn(
            "relative shrink-0 hover:text-foreground/80",
            mobile ? "size-8" : "size-6"
          )}
          title={label}
          aria-label={label}
          aria-busy={active || undefined}
        >
          <UpdateTriggerIcon active={active} mobile={mobile} />
          {appBadge || pluginBadge ? (
            <span
              aria-hidden="true"
              className="absolute top-0.5 right-0.5 size-1.5 rounded-full bg-destructive ring-1 ring-background"
            />
          ) : null}
        </Button>
      </DialogTrigger>
      <TitleBarUpdateDialog
        update={update}
        dialog={dialog}
        open={open}
        close={() => setOpen(false)}
      />
    </Dialog>
  )
}

export function TitleBarUpdateControl({
  mobile = false,
}: {
  mobile?: boolean
}) {
  const visible = useBrandVisibility()
  const update = useAppUpdate()
  if (!update) return null
  if (!visible("updates")) return null
  return <TitleBarUpdateControlInner update={update} mobile={mobile} />
}
