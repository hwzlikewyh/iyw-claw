"use client"

import { ExternalLink } from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import type { UpdateContextValue } from "@/components/providers/update-provider"
import { Button } from "@/components/ui/button"
import { openUrl } from "@/lib/platform"
import { usesTauriUpdater } from "@/lib/updater"
import { DesktopUpdateProgress } from "./desktop-update-progress"
import {
  getLifecycleErrorKind,
  getUpdateErrorKey,
  getVisibleUpdate,
  type UpdateDialogState,
} from "./title-bar-update-model"
import { ReleaseNotes } from "./title-bar-update-release-details"
import {
  hasUpdateTaskStatus,
  UpdateRecoveryNotice,
  UpdateTaskActions,
  UpdateTaskStatus,
} from "./title-bar-update-tasks"
import { UpdateCenter } from "./update-center/center"
import { appRow, type CenterProps } from "./update-center/model"

const LATEST_RELEASE_URL =
  "https://github.com/hwzlikewyh/iyw-claw/releases/latest"

function AppFeedback({ update, dialog }: CenterProps) {
  const t = useTranslations("SystemSettings")
  const kind =
    dialog.checkErrorKind ?? getLifecycleErrorKind(update.state, dialog.details)
  const tasks = hasUpdateTaskStatus(update)
  if (
    !kind &&
    !tasks &&
    !update.state.recoveryError &&
    update.state.status !== "downloading"
  )
    return null
  return (
    <div className="space-y-2 pb-3 text-[13px] leading-5 [overflow-wrap:anywhere] sm:pl-10">
      <DesktopUpdateProgress state={update.state} />
      {tasks ? (
        <UpdateTaskStatus update={update} />
      ) : kind ? (
        <p className="text-destructive" role="alert">
          {t(
            getUpdateErrorKey(kind, dialog.checkErrorKind ? "check" : "install")
          )}
        </p>
      ) : null}
      <UpdateRecoveryNotice update={update} />
    </div>
  )
}

function ManualUpdate({ dialog }: { dialog: UpdateDialogState }) {
  const t = useTranslations("SystemSettings")
  const center = useTranslations("UpdateCenter")
  if (dialog.details.runtime === "docker")
    return <p>{t("dockerUpgradeHint")}</p>
  if (usesTauriUpdater()) return <p>{center("appManaged")}</p>
  return (
    <Button
      variant="outline"
      onClick={() =>
        void openUrl(LATEST_RELEASE_URL).catch(() =>
          toast.error(center("unavailable"))
        )
      }
    >
      <ExternalLink />
      {t("viewRelease", {
        version: dialog.details.availableUpdate?.version ?? "",
      })}
    </Button>
  )
}

function UpdateOptions({ update }: { update: UpdateContextValue }) {
  const t = useTranslations("UpdateCenter")
  const { status, version } = update.state
  if (!usesTauriUpdater() || !version || update.isBusy) return null
  if (status === "waiting_for_tasks")
    return <UpdateTaskActions update={update} />
  if (!["ready_to_install", "available", "error"].includes(status)) return null
  return (
    <details className="space-y-3 text-sm">
      <summary className="cursor-pointer text-muted-foreground">
        {t("restartOptions")}
      </summary>
      <UpdateTaskActions update={update} />
    </details>
  )
}

function AppDetails(props: CenterProps) {
  const t = useTranslations("UpdateCenter")
  const { update, dialog } = props
  const row = appRow(props)
  const offer = row.version
    ? getVisibleUpdate(update.state, dialog.details)
    : null
  return (
    <>
      <AppFeedback {...props} />
      {row.status === "external" ? (
        <ManualUpdate dialog={dialog} />
      ) : (
        <p className="text-sm text-muted-foreground" role="status">
          {row.status === "downloaded"
            ? t("transferReady")
            : t(`status.${row.status}`)}
        </p>
      )}
      {offer?.body && (
        <section className="space-y-2">
          <h4 className="text-sm font-medium">{t("releaseNotes")}</h4>
          <ReleaseNotes text={offer.body} version={offer.version} />
        </section>
      )}
      {offer && dialog.details.canInstall && <UpdateOptions update={update} />}
    </>
  )
}

export function TitleBarUpdateDialog(
  props: CenterProps & { close: () => void }
) {
  return (
    <UpdateCenter
      {...props}
      appDetails={<AppDetails {...props} />}
      appProgress={<AppFeedback {...props} />}
    />
  )
}
