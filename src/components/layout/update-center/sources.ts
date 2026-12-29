import { browserApi } from "@/lib/browser-api"
import { brandVisible } from "@/lib/brand-visibility"
import {
  getSkillAutoUpdateSettings,
  updateSkillAutoUpdateSettings,
} from "@/lib/api"
import { computerDriverInstall } from "@/lib/computer/computer-api"
import { getTransport, type Transport } from "@/lib/transport"
import {
  getAppUpdatePreferences,
  updateAppUpdatePreferences,
  usesTauriUpdater,
} from "@/lib/updater"
import type { Entry, Inventory, Mode, Preferences, Section } from "./model"

const INVENTORY_TIMEOUT = 120_000
const OPERATION_TIMEOUT = 1_900_000
const mode = (enabled: boolean, download: boolean): Mode =>
  enabled ? "auto" : download ? "download" : "manual"
export async function readPreferences(): Promise<Preferences> {
  const [app, skill] = await Promise.all([
    usesTauriUpdater() ? getAppUpdatePreferences() : null,
    brandVisible("skills")
      ? (getSkillAutoUpdateSettings() as Promise<{
          enabled: boolean
          downloadOnly?: boolean
        }>)
      : null,
  ])
  return {
    system: app
      ? mode(
          app.autoCheck && app.silentAutoUpdate,
          app.autoCheck && app.autoDownload !== false
        )
      : "manual",
    extensions: skill
      ? mode(skill.enabled, Boolean(skill.downloadOnly))
      : "manual",
  }
}
export async function savePreferences(
  transport: Transport,
  before: Preferences,
  next: Preferences
) {
  if (transport !== getTransport()) throw new Error("host changed")
  if (before.system !== next.system && usesTauriUpdater()) {
    await updateAppUpdatePreferences({
      autoCheck: true,
      autoDownload: next.system !== "manual",
      silentAutoUpdate: next.system === "auto",
    })
  }
  if (transport !== getTransport()) throw new Error("host changed")
  if (brandVisible("skills") && before.extensions !== next.extensions) {
    const settings = {
      enabled: next.extensions === "auto",
      downloadOnly: next.extensions === "download",
    }
    await updateSkillAutoUpdateSettings(settings)
  }
}
export async function inventory(
  transport: Transport,
  section: Section
): Promise<Inventory> {
  if (
    (section === "market" || section === "connectors") &&
    !brandVisible("skills")
  )
    return { items: [], incomplete: false }
  if (section === "connectors" && !brandVisible("settings.connectors"))
    return { items: [], incomplete: false }
  const result = await transport.call<Inventory>(
    "update_center_inventory",
    { section },
    { timeoutMs: INVENTORY_TIMEOUT }
  )
  result.items = result.items.filter(
    (item) => item.kind !== "agent" || item.id !== "codex"
  )
  if (
    section === "environment" &&
    usesTauriUpdater() &&
    transport === getTransport() &&
    result.device?.managed
  ) {
    const browser = await browserApi.engineSettings().catch(() => null)
    if (
      browser &&
      !browser.fullBrowserInstalled &&
      !result.items.some((row) => row.id === "chromix")
    ) {
      result.items.push({
        kind: "component",
        id: "browser",
        version: "",
        installed: "",
        name: "",
        status: "optional",
      })
    }
  }
  return result
}
export function operate(
  transport: Transport,
  row: Entry,
  prepareOnly: boolean
) {
  const { kind, id, installed, version } = row
  const operation = { target: { kind, id, installed, version }, prepareOnly }
  return transport.call<string>(
    "update_center_operation",
    { operation },
    { timeoutMs: OPERATION_TIMEOUT }
  )
}
export async function installOptional(row: Entry) {
  if (row.id === "browser" && usesTauriUpdater()) {
    const status = await browserApi.installFullEngine()
    if (!status.fullBrowserInstalled)
      throw new Error(status.fullBrowserError || "browser")
    return
  }
  if (row.id === "cua-driver") {
    const driver = await computerDriverInstall()
    if (driver.error || !driver.installed.includes(driver.version))
      throw new Error("driver")
    return
  }
  throw new Error("Unsupported component")
}
