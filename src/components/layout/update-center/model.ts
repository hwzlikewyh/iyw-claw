import type { UpdateContextValue } from "@/components/providers/update-provider"
import { isValidSemVer } from "@/components/skills/skill-market-semver"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import { extractAppCommandError } from "@/lib/app-error"
import { APP_NAME } from "@/lib/brand"
import { isAgentType } from "@/lib/types"
import {
  getLifecycleErrorKind,
  getVisibleUpdate,
  type UpdateDialogState,
} from "../title-bar-update-model"

export const INVENTORY_TTL_MS = 60_000
export const sections = [
  "agents",
  "environment",
  "market",
  "connectors",
] as const
export type Section = (typeof sections)[number]
export const tabs = [
  "overview",
  "agent",
  "environment",
  "component",
  "skill",
  "connector",
  "plugin",
  "history",
] as const
export type Tab = (typeof tabs)[number]
export type Kind = Exclude<Tab, "overview" | "history"> | "app"
export type Group = "system" | "extensions"
export type Mode = "auto" | "download" | "manual"
export type Preferences = Record<Group, Mode>
export interface Device {
  os: string
  arch: string
  systemVersion?: string | null
  managed: boolean
  appUpdate: boolean
}
export interface Entry {
  kind: Kind
  id: string
  installed: string
  version: string
  name: string
  slug?: string
  status:
    | "ready"
    | "current"
    | "available"
    | "downloaded"
    | "pending"
    | "repair"
    | "optional"
    | "incompatible"
    | "unknown"
    | "unavailable"
    | "review"
    | "pinned"
    | "checking"
    | "downloading"
    | "verifying"
    | "restart"
    | "waiting"
    | "installing"
    | "failed"
    | "external"
  canDownload?: boolean
  note?: string | null
  releaseId?: string
  channel?: string
}
export type Inventory = {
  items: Entry[]
  incomplete: boolean
  device?: Device | null
}
export interface Snapshot {
  rows: Entry[]
  device?: Device | null
  preferences?: Preferences
  checking: boolean
  failed: Section[]
  active: string | null
  errors: Record<string, string>
}
export type CenterProps = {
  update: UpdateContextValue
  dialog: UpdateDialogState
  open: boolean
}
export const belongs = (row: Entry, section: Section) => {
  if (section === "environment")
    return row.kind === "environment" || row.kind === "component"
  if (section === "agents") return row.kind === "agent"
  if (section === "market") return row.kind === "skill" || row.kind === "plugin"
  return row.kind === "connector"
}
export const groupFor = (kind: Kind): Group =>
  kind === "skill" || kind === "connector" || kind === "plugin"
    ? "extensions"
    : "system"
export const canUpdate = (row: Entry) =>
  row.status === "available" ||
  row.status === "downloaded" ||
  (row.kind === "app" && row.status === "failed" && Boolean(row.version))
const PLATFORM_KEY = "SkillMarketV2.install.platformUnsupported"
export function marketBlock(row: Entry) {
  if (row.status !== "incompatible") return null
  if (row.kind !== "plugin" && row.kind !== "skill") return null
  if (row.note === PLATFORM_KEY) return "platform"
  return row.note && isValidSemVer(row.note) ? "version" : "unknown"
}
export function operationFailure(row: Entry, error: unknown): Partial<Entry> {
  if (row.kind === "plugin" || row.kind === "skill") {
    const details = extractAppCommandError(error)
    const platform = details?.i18n_key === PLATFORM_KEY
    if (platform || details?.detail === "SKILL_CLIENT_INCOMPATIBLE") {
      return {
        status: "incompatible",
        canDownload: false,
        note: platform ? PLATFORM_KEY : details?.i18n_params?.minimum,
      }
    }
  }
  return { status: "available", canDownload: false }
}
export const keyFor = (row: Entry) =>
  JSON.stringify([
    row.kind,
    row.id,
    row.installed,
    row.version,
    row.releaseId,
    row.channel,
  ])
export function rowName(row: Entry) {
  if (row.kind === "app") return APP_NAME
  if (row.kind === "agent" && isAgentType(row.id))
    return getAgentDisplayName(row.id)
  return row.name || row.id
}
export function deviceLabel(device?: Device | null) {
  if (!device) return ""
  const { os, arch, systemVersion } = device
  const platform =
    {
      darwin: "macOS",
      windows: "Windows",
      windows7: "Windows 7",
      linux: "Linux",
    }[os] ?? os
  const cpu =
    os === "darwin"
      ? arch === "aarch64"
        ? "Apple Silicon"
        : "Intel"
      : ({ x86_64: "x64", aarch64: "ARM64", i686: "x86" }[arch] ?? arch)
  return [platform, systemVersion].filter(Boolean).join(" ") + " · " + cpu
}
function appStatus(
  { update, dialog }: CenterProps,
  device?: Device | null
): Entry["status"] {
  const { status } = update.state
  if (device?.appUpdate === false) return "external"
  if (status === "ready_to_restart") return "restart"
  if (status === "waiting_for_tasks") return "waiting"
  if (status === "verifying" || status === "downloading") return status
  if (
    update.isRestarting ||
    ["restarting", "preparing_restart", "installing"].includes(status)
  )
    return "installing"
  if (dialog.checking || status === "checking") return "checking"
  if (
    dialog.checkErrorKind ||
    getLifecycleErrorKind(update.state, dialog.details)
  )
    return "failed"
  if (!dialog.details.loaded) return "checking"
  if (!getVisibleUpdate(update.state, dialog.details))
    return dialog.details.checked || update.state.lastCheckedAt
      ? "current"
      : "unknown"
  if (!dialog.details.canInstall) return "external"
  return status === "ready_to_install" ? "downloaded" : "available"
}
export function appRow(props: CenterProps, device?: Device | null): Entry {
  const { update, dialog } = props
  const failure = getLifecycleErrorKind(update.state, dialog.details)
  const retryCheck =
    dialog.checkErrorKind ||
    failure === "check_timeout" ||
    failure === "offer_changed" ||
    (update.state.status === "error" && !dialog.details.canInstall)
  const offer = retryCheck
    ? null
    : getVisibleUpdate(update.state, dialog.details)
  return {
    kind: "app",
    id: "app",
    installed: dialog.details.currentVersion,
    version: offer?.version ?? "",
    name: APP_NAME,
    status: appStatus(props, device),
    note: offer?.body,
    releaseId: offer?.releaseId,
    channel: offer?.channel,
  }
}
export const versionText = (version: string) =>
  !version || version === "unknown" ? "—" : "v" + version.replace(/^v/i, "")
export function sorted(rows: Entry[]) {
  const priority = [
    "environment",
    "component",
    "agent",
    "skill",
    "connector",
    "plugin",
    "app",
  ]
  return [...rows].sort(
    (a, b) => priority.indexOf(a.kind) - priority.indexOf(b.kind)
  )
}
