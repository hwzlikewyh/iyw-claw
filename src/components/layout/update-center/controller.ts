import { useEffect, useSyncExternalStore } from "react"
import { invalidateAgentSkillsCache } from "@/hooks/use-agent-skills"
import {
  getTransport,
  onTransportChange,
  type Transport,
} from "@/lib/transport"
import { toErrorMessage } from "@/lib/app-error"
import {
  notifySkillMarketInstallationsChanged,
  onSkillMarketInstallationsChanged,
} from "@/lib/skill-market-installation-events"
import {
  belongs,
  canUpdate,
  groupFor,
  keyFor,
  operationFailure,
  INVENTORY_TTL_MS,
  sections,
  sorted,
  type Entry,
  type Preferences,
  type Section,
  type Snapshot,
} from "./model"
import {
  installOptional,
  inventory,
  operate,
  readPreferences,
  savePreferences,
} from "./sources"

const INITIAL: Snapshot = {
  rows: [],
  checking: false,
  failed: [],
  active: null,
  errors: {},
}
const PREFETCH_LIMIT = 2
// 同一宿主共享检查和安装状态，关闭弹窗不会取消已经提交的操作。
class UpdateController {
  private state = INITIAL
  private listeners = new Set<() => void>()
  private downloads = new Map<string, Promise<void>>()
  private pending = new Set<string>()
  private epoch = 0
  private preferencesEpoch = 0
  private refreshedAt = 0
  constructor(private transport: Transport) {}
  subscribe = (notify: () => void) => {
    this.listeners.add(notify)
    const stop = onSkillMarketInstallationsChanged(() => {
      this.refreshedAt = 0
    })
    return () => {
      stop()
      this.listeners.delete(notify)
    }
  }
  snapshot = () => this.state
  private patch(next: Partial<Snapshot>) {
    this.state = { ...this.state, ...next }
    for (const notify of this.listeners) notify()
  }
  private current = () => this.transport === getTransport()
  private refresh = async (section: Section) => {
    try {
      const result = await inventory(this.transport, section)
      if (!this.current()) return
      const others = this.state.rows.filter((row) => !belongs(row, section))
      this.patch({
        rows: [...others, ...result.items],
        failed: this.state.failed.filter((failed) => failed !== section),
        device: result.device ?? this.state.device,
      })
      if (!result.incomplete) return
    } catch {
      if (!this.current()) return
      this.patch({
        rows: this.state.rows.filter((row) => !belongs(row, section)),
      })
    }
    this.patch({ failed: [...new Set([...this.state.failed, section])] })
  }
  open = () => {
    if (
      Date.now() - this.refreshedAt < INVENTORY_TTL_MS &&
      this.state.preferences &&
      !this.state.failed.length
    )
      return this.loadPreferences().then(() => this.prepare())
    return this.check()
  }
  check = async () => {
    if (this.state.active || this.state.checking || !this.current()) return
    this.epoch++
    this.patch({ checking: true, failed: [], errors: {} })
    try {
      await Promise.all([this.loadPreferences(), ...sections.map(this.refresh)])
      if (this.current()) {
        this.refreshedAt = Date.now()
        return this.state.failed
      }
    } finally {
      this.patch({ checking: false })
      this.prepare()
    }
  }
  loadSettings = async (checkDevice: boolean) => {
    if (checkDevice && !this.state.device && !this.state.checking)
      await this.refresh("environment")
    await this.loadPreferences()
  }
  loadPreferences = async () => {
    const request = ++this.preferencesEpoch
    try {
      const preferences = await readPreferences()
      if (request === this.preferencesEpoch && this.current())
        this.patch({ preferences })
    } catch {
      if (request === this.preferencesEpoch && this.current())
        this.patch({ preferences: undefined })
    }
  }
  save = async (next: Preferences, before: Preferences) => {
    if (!this.current() || this.state.checking || this.state.active)
      throw new Error("Update preferences unavailable")
    try {
      await savePreferences(this.transport, before, next)
      if (!this.current()) throw new Error("host changed")
    } finally {
      if (this.current()) {
        await this.loadPreferences()
        this.prepare()
      }
    }
  }
  private prepare() {
    if (!this.current() || this.state.checking) return
    const epoch = this.epoch
    let environmentBusy = this.state.rows.some(
      (row) => belongs(row, "environment") && this.downloads.has(keyFor(row))
    )
    for (const row of this.state.rows) {
      if (this.downloads.size >= PREFETCH_LIMIT) break
      if (row.status !== "available" || !row.canDownload) continue
      const key = keyFor(row)
      // 安装时只提前准备同批后续项目，运行环境由安装流程独占。
      if (this.state.active && !this.pending.has(key)) continue
      const environment = belongs(row, "environment")
      if (environment && (this.state.active || environmentBusy)) continue
      const mode = this.state.preferences?.[groupFor(row.kind)]
      if (
        !mode ||
        mode === "manual" ||
        this.downloads.has(key) ||
        this.state.errors[key]
      )
        continue
      if (environment) environmentBusy = true
      const download = this.download(row, epoch).finally(() => {
        this.downloads.delete(key)
        this.prepare()
      })
      this.downloads.set(key, download)
    }
  }
  private download = async (row: Entry, epoch: number) => {
    const key = keyFor(row)
    let patch: Partial<Entry>
    try {
      const result = await operate(this.transport, row, true)
      patch =
        result === "downloaded"
          ? { status: "downloaded" }
          : { canDownload: false }
    } catch (error) {
      patch = operationFailure(row, error)
    }
    if (this.current() && epoch === this.epoch && this.state.active !== key)
      this.replace(row, patch)
  }
  private replace(row: Entry, patch: Partial<Entry>) {
    const key = keyFor(row)
    this.patch({
      rows: this.state.rows.map((r) =>
        keyFor(r) === key ? { ...r, ...patch } : r
      ),
    })
  }
  private async install(row: Entry) {
    const key = keyFor(row)
    const errors = { ...this.state.errors }
    delete errors[key]
    this.pending.delete(key)
    this.patch({ active: key, errors })
    this.prepare()
    await this.downloads.get(key)
    if (!this.current()) return false
    try {
      const outcome = await operate(this.transport, row, false)
      if (!this.current()) return false
      if (groupFor(row.kind) === "extensions") {
        const rows = this.state.rows.filter((item) => keyFor(item) !== key)
        this.patch({ rows })
        invalidateAgentSkillsCache()
      } else if (outcome === "pending") this.replace(row, { status: "pending" })
      else this.replace(row, { status: "current", installed: row.version })
      return true
    } catch (error) {
      if (!this.current()) return false
      const failure = operationFailure(row, error)
      this.replace(row, failure)
      if (failure.status !== "incompatible")
        this.patch({
          errors: { ...this.state.errors, [key]: toErrorMessage(error) },
        })
      return false
    }
  }
  run = async (rows: Entry[], startApp: (row: Entry) => Promise<boolean>) => {
    if (this.state.active || this.state.checking || !this.current())
      return false
    if (!rows.length || rows.some((row) => !canUpdate(row))) return false
    const current = new Set(this.state.rows.filter(canUpdate).map(keyFor))
    if (rows.some((row) => row.kind !== "app" && !current.has(keyFor(row))))
      return false
    let ok = true
    let pluginsChanged = false
    this.pending = new Set(rows.map(keyFor))
    try {
      for (const row of sorted(rows.filter(canUpdate))) {
        if (!this.current()) return false
        if (row.kind === "app") {
          if (ok) {
            this.patch({ active: keyFor(row) })
            if (!(await startApp(row))) return null
          }
        } else if (!(await this.install(row))) {
          ok = false
          if (row.kind === "environment") break
        } else if (row.kind === "plugin") pluginsChanged = true
      }
      return ok
    } finally {
      this.pending.clear()
      this.patch({ active: null })
      this.prepare()
      if (pluginsChanged && this.current()) {
        try {
          notifySkillMarketInstallationsChanged()
        } catch {
          console.warn("[update-center] plugin refresh notification failed")
        }
      }
    }
  }
  optional = async (row: Entry) => {
    if (this.state.active || this.state.checking || !this.current()) return
    this.patch({ active: keyFor(row) })
    try {
      await installOptional(row)
      await this.refresh("environment")
    } finally {
      this.patch({ active: null })
      this.prepare()
    }
  }
}
const controllers = new WeakMap<Transport, UpdateController>()
function currentController(transport: Transport) {
  let controller = controllers.get(transport)
  if (!controller) {
    controller = new UpdateController(transport)
    controllers.set(transport, controller)
  }
  return controller
}
export function useUpdateCenter(open: boolean) {
  const transport = useSyncExternalStore(
    onTransportChange,
    getTransport,
    getTransport
  )
  const controller = currentController(transport)
  const state = useSyncExternalStore(
    controller.subscribe,
    controller.snapshot,
    () => INITIAL
  )
  useEffect(() => {
    if (open) void controller.open()
  }, [open, controller])
  return { ...state, controller }
}
export type CenterState = ReturnType<typeof useUpdateCenter>
