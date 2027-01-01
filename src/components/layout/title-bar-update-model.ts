import { extractAppCommandError } from "@/lib/app-error"
import {
  type AppUpdateCheckResult,
  getCurrentAppVersion,
  getServerUpdateStatus,
  usesTauriUpdater,
  normalizeAppUpdateError,
  type AppUpdateErrorKind,
  type AppUpdateInfo,
  type AppUpdateState,
} from "@/lib/updater"

export const ACTIVE_UPDATE_STATUSES = new Set<AppUpdateState["status"]>([
  "checking",
  "downloading",
  "verifying",
  "installing",
  "preparing_restart",
  "restarting",
])

export interface UpdateDetails {
  currentVersion: string
  canInstall: boolean
  checked: boolean
  checkedSeq: number | null
  liveProgress: boolean | null
  loaded: boolean
  runtime?: string
  availableUpdate: AppUpdateInfo | null
}

export interface UpdateDialogState {
  details: UpdateDetails
  checking: boolean
  checkErrorKind: AppUpdateErrorKind | null
  runCheck: () => Promise<void>
}

function isMissingUpdateStatusRoute(error: unknown): boolean {
  const outer = extractAppCommandError(error)
  if (outer?.code === "not_implemented") return true
  if (!outer?.detail) return false
  return (
    extractAppCommandError(new Error(outer.detail))?.code === "not_implemented"
  )
}

export async function loadUpdateDetails(): Promise<UpdateDetails> {
  if (usesTauriUpdater()) {
    return {
      currentVersion: await getCurrentAppVersion(),
      canInstall: true,
      checked: false,
      checkedSeq: null,
      liveProgress: true,
      loaded: true,
      availableUpdate: null,
    }
  }
  let liveProgress: boolean | null = null
  try {
    const status = await getServerUpdateStatus()
    if (status) {
      return {
        currentVersion: status.currentVersion,
        canInstall: status.selfUpdateSupported && Boolean(status.liveProgress),
        checked: false,
        checkedSeq: null,
        liveProgress: Boolean(status.liveProgress),
        loaded: true,
        runtime: status.runtime,
        availableUpdate: null,
      }
    }
  } catch (error) {
    if (isMissingUpdateStatusRoute(error)) liveProgress = false
    console.warn("[TitleBarUpdate] failed to load server capability:", error)
  }
  return {
    currentVersion: await getCurrentAppVersion(),
    canInstall: false,
    checked: false,
    checkedSeq: null,
    liveProgress,
    loaded: true,
    availableUpdate: null,
  }
}

export function detailsFromCheck(
  result: AppUpdateCheckResult,
  checkedSeq: number
): UpdateDetails {
  return {
    currentVersion: result.currentVersion,
    canInstall:
      usesTauriUpdater() ||
      Boolean(result.selfUpdateSupported && result.liveProgress),
    checked: true,
    checkedSeq,
    liveProgress: usesTauriUpdater() || Boolean(result.liveProgress),
    loaded: true,
    runtime: result.runtime,
    availableUpdate: result.update,
  }
}

export type UpdateErrorKey =
  | "updateErrors.installerOpen"
  | "updateErrors.installerHandoff"
  | "updateErrors.filesInUse"
  | "updateErrors.installPath"
  | "updateErrors.permission"
  | "updateErrors.integrity"
  | "updateErrors.offerChanged"
  | "updateErrors.storage"
  | "updateErrors.sourceUnavailable"
  | "updateErrors.checkTimeout"
  | "updateErrors.network"
  | "updateErrors.downloadFailed"
  | "updateErrors.installFailed"
  | "updateErrors.tasksActive"
  | "updateErrors.unknown"

export function hasFreshCheck(
  state: AppUpdateState,
  details: UpdateDetails
): boolean {
  return details.checked && details.checkedSeq === state.seq
}

export function getLifecycleErrorKind(
  state: AppUpdateState,
  details: UpdateDetails
): AppUpdateErrorKind | null {
  if (
    state.status !== "error" ||
    !state.error ||
    hasFreshCheck(state, details)
  ) {
    return null
  }
  return normalizeAppUpdateError(state.error).kind
}

export function getVisibleUpdate(
  state: AppUpdateState,
  details: UpdateDetails
): AppUpdateInfo | null {
  if (state.status === "error" && hasFreshCheck(state, details)) {
    return details.availableUpdate
  }
  if (!state.version) {
    return hasFreshCheck(state, details) ? details.availableUpdate : null
  }
  return {
    version: state.version,
    body: state.notes ?? "",
    date: state.pubDate,
    releaseId: state.releaseId,
    channel: state.channel,
    updatePolicy: state.updatePolicy,
    enforceAfter: state.enforceAfter,
  }
}

export function getUpdateErrorKey(
  kind: AppUpdateErrorKind,
  action: "check" | "install"
): UpdateErrorKey {
  switch (kind) {
    case "installer_open":
      return "updateErrors.installerOpen"
    case "installer_handoff":
      return "updateErrors.installerHandoff"
    case "files_in_use":
      return "updateErrors.filesInUse"
    case "install_path":
      return "updateErrors.installPath"
    case "permission":
      return "updateErrors.permission"
    case "integrity":
      return "updateErrors.integrity"
    case "offer_changed":
      return "updateErrors.offerChanged"
    case "storage":
      return "updateErrors.storage"
    case "tasks_active":
      return "updateErrors.tasksActive"
    case "source_unreachable":
      return "updateErrors.sourceUnavailable"
    case "check_timeout":
      return "updateErrors.checkTimeout"
    case "network":
      return "updateErrors.network"
    case "download_failed":
      return "updateErrors.downloadFailed"
    case "install_failed":
      return "updateErrors.installFailed"
    case "unknown":
    default:
      return action === "install"
        ? "updateErrors.installFailed"
        : "updateErrors.unknown"
  }
}
