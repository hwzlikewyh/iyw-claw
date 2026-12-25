import { useEffect, useSyncExternalStore } from "react"
import { invalidateAgentSkillsCache } from "@/hooks/use-agent-skills"
import {
  getTransport,
  onTransportChange,
  type Transport,
} from "@/lib/transport"
import { toErrorMessage } from "@/lib/app-error"
import {
  canUpdate,
  groupFor,
  keyFor,
  sections,
  sorted,
  type Device,
  type Entry,
  type Preferences,
  type Section,
} from "./model"
import {
  installOptional,
  inventory,
  operate,
  readPreferences,
  savePreferences,
} from "./sources"

interface Snapshot {
  rows: Entry[]
  device?: Device | null
  preferences?: Preferences
  checking: boolean
  failed: Section[]
  active: string | null
  fetching: string | null
  errors: Record<string, string>
}
const INITIAL: Snapshot = {
  rows: [],
  checking: false,
  failed: [],
  active: null,
  fetching: null,
  errors: {},
}
const belongs = (row: Entry, section: Section) => {
  if (section === "environment")
    return row.kind === "environment" || row.kind === "component"
  if (section === "agents") return row.kind === "agent"
  if (section === "market") return row.kind === "skill" || row.kind === "plugin"
  return row.kind === "connector"
}

// 同一宿主共享检查和安装状态，关闭弹窗不会取消已经提交的操作。
class UpdateController {
  private state = INITIAL
  private listeners = new Set<() => void>()
  private downloads = new Map<string, Promise<void>>()
  private queue = Promise.resolve()
  private epoch = 0
  constructor(private transport: Transport) {}
  subscribe = (notify: () => void) => {
    this.listeners.add(notify)
    return () => {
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
  check = async () => {
    if (this.state.active || this.state.checking || !this.current()) return
    this.epoch++
    this.patch({ checking: true, failed: [], rows: [], errors: {} })
    const preferences = this.loadPreferences()
    await Promise.all(
      sections.map(async (section) => {
        await Promise.all([this.refresh(section), preferences])
        this.prepare()
      })
    )
    this.patch({ checking: false })
    this.prepare()
  }
  private loadPreferences = async () => {
    try {
      this.patch({ preferences: await readPreferences() })
    } catch {
      this.patch({ preferences: undefined })
    }
  }
  save = async (next: Preferences) => {
    const before = this.state.preferences
    if (!this.current() || !before) return
    try {
      await savePreferences(this.transport, before, next)
    } finally {
      if (this.current()) {
        await this.loadPreferences()
        this.prepare()
      }
    }
  }
  private prepare() {
    if (!this.current()) return
    const epoch = this.epoch
    for (const row of this.state.rows.filter(
      (row) => row.status === "available" && row.canDownload
    )) {
      const key = keyFor(row)
      if (this.downloads.has(key) || this.state.errors[key]) continue
      const download = this.queue.then(() => this.download(row, epoch))
      this.queue = download.finally(() => {
        this.downloads.delete(key)
        if (this.epoch !== epoch && this.current()) this.prepare()
      })
      this.downloads.set(key, this.queue)
    }
  }
  private download = async (row: Entry, epoch: number) => {
    const mode = this.state.preferences?.[groupFor(row.kind)]
    if (
      !this.current() ||
      epoch !== this.epoch ||
      !mode ||
      mode === "manual" ||
      this.state.active
    )
      return
    const key = keyFor(row)
    this.patch({ fetching: key })
    try {
      const result = await operate(this.transport, row, true)
      if (result === "downloaded" && this.current() && epoch === this.epoch)
        this.replace(row, { status: "downloaded" })
    } catch {
      // 预下载失败仍保留手动更新入口，实际安装将重新申请票据。
      if (epoch === this.epoch) this.replace(row, { canDownload: false })
    } finally {
      this.patch({ fetching: null })
    }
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
    this.patch({ active: key, errors })
    await this.downloads.get(key)
    if (!this.current()) return false
    try {
      const outcome = await operate(this.transport, row, false)
      if (!this.current()) return false
      if (groupFor(row.kind) === "extensions") {
        this.patch({
          rows: this.state.rows.filter((item) => keyFor(item) !== key),
        })
        invalidateAgentSkillsCache()
      } else if (outcome === "pending") this.replace(row, { status: "pending" })
      else this.replace(row, { status: "current", installed: row.version })
      return true
    } catch (error) {
      this.patch({
        errors: { ...this.state.errors, [key]: toErrorMessage(error) },
      })
      return false
    }
  }
  run = async (rows: Entry[], startApp: (row: Entry) => Promise<void>) => {
    if (this.state.active || !this.current()) return false
    if (!rows.length || rows.some((row) => !canUpdate(row))) return false
    const current = new Set(this.state.rows.filter(canUpdate).map(keyFor))
    if (rows.some((row) => row.kind !== "app" && !current.has(keyFor(row))))
      return false
    let ok = true
    try {
      for (const row of sorted(rows.filter(canUpdate))) {
        if (!this.current()) return false
        if (row.kind === "app") {
          if (ok) {
            this.patch({ active: keyFor(row) })
            await startApp(row)
          }
        } else if (!(await this.install(row))) {
          ok = false
          if (row.kind === "environment") break
        }
      }
      return ok
    } finally {
      this.patch({ active: null })
      this.prepare()
    }
  }
  optional = async (row: Entry) => {
    if (this.state.active || !this.current()) return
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
    if (open) void controller.check()
  }, [open, controller])
  return { ...state, controller }
}
export type CenterState = ReturnType<typeof useUpdateCenter>
