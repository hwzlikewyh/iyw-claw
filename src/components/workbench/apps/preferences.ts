"use client"

import { useMemo, useSyncExternalStore } from "react"
import { useIywAccount } from "@/contexts/iyw-account-context"
import { getActiveRemoteConnectionId, onTransportChange } from "@/lib/transport"
import type { Placement, WorkbenchProject } from "./entries"

export type Binding = {
  tab: string
  conversation: number | null
  folder: number
}
type Pin = { id: string; placement: Exclude<Placement, "none"> }
type Preferences = {
  pins: Pin[]
  home: string | null
  bindings: Record<string, Binding>
  projects: WorkbenchProject[]
  groupEntries: Record<string, string>
  lastCreator: string | null
}
const initial = (): Preferences => ({
  pins: [],
  home: null,
  bindings: {},
  projects: [],
  groupEntries: {},
  lastCreator: null,
})
const remoteId = () => getActiveRemoteConnectionId() ?? "local"
const channels = new EventTarget()
const volatile = new Map<string, string>()

export function useWorkbenchScope() {
  const { profile, status } = useIywAccount()
  const backend = useSyncExternalStore(
    onTransportChange,
    remoteId,
    () => "local" as const
  )
  if (
    status !== "authenticated" ||
    !profile?.user_id ||
    profile.workspace_pending
  )
    return ""
  return (
    "iyw.workbench.v1." +
    JSON.stringify([backend, profile.org_code ?? null, profile.user_id])
  )
}

function validProject(item: WorkbenchProject) {
  return (
    typeof item?.appId === "string" &&
    typeof item.name === "string" &&
    Number.isSafeInteger(item.folderId) &&
    item.folderId > 0 &&
    Number.isFinite(item.visited)
  )
}

function parse(raw: string | null) {
  try {
    const data = JSON.parse(raw || "{}") as Partial<Preferences>
    const ids = new Set<string>()
    const pins = (data.pins || []).filter((pin) => {
      if (
        !pin?.id ||
        ids.has(pin.id) ||
        !["rail", "workspace"].includes(pin.placement)
      )
        return false
      ids.add(pin.id)
      return true
    })
    const bindings = Object.fromEntries(
      Object.entries(data.bindings ?? {}).filter(
        ([, value]) =>
          typeof value?.tab === "string" &&
          Number.isSafeInteger(value.folder) &&
          (value.conversation === null ||
            Number.isSafeInteger(value.conversation))
      )
    )
    return {
      pins,
      bindings,
      projects: (data.projects || []).filter(validProject),
      groupEntries: Object.fromEntries(
        Object.entries(data.groupEntries ?? {}).filter(
          ([id, entry]) =>
            Number.isSafeInteger(Number(id)) && typeof entry === "string"
        )
      ),
      home: typeof data.home === "string" ? data.home : null,
      lastCreator:
        typeof data.lastCreator === "string" ? data.lastCreator : null,
    }
  } catch {
    return initial()
  }
}

function snapshot(key: string) {
  if (!key) return null
  if (volatile.has(key)) return volatile.get(key) ?? null
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

export function readPreferences(key: string) {
  return parse(snapshot(key))
}

export function updatePreferences(
  key: string,
  edit: (draft: Preferences) => void
) {
  if (!key) return
  const value = readPreferences(key)
  edit(value)
  const next = JSON.stringify(value)
  if (snapshot(key) === next) return
  try {
    localStorage.setItem(key, next)
    volatile.delete(key)
  } catch {
    volatile.set(key, next)
    console.warn("[workbench] preferences available in this window only")
  }
  channels.dispatchEvent(new Event("change"))
}

function subscribe(callback: () => void) {
  window.addEventListener("storage", callback)
  channels.addEventListener("change", callback)
  return () => {
    window.removeEventListener("storage", callback)
    channels.removeEventListener("change", callback)
  }
}

export function usePreferences(key: string) {
  const raw = useSyncExternalStore(
    subscribe,
    () => snapshot(key),
    () => null
  )
  const data = useMemo(() => parse(raw), [raw])
  function place(id: string, placement: Placement) {
    updatePreferences(key, (draft) => {
      draft.pins = draft.pins.filter((item) => item.id !== id)
      if (placement !== "none") draft.pins.push({ id, placement })
    })
  }
  function moveTo(id: string, targetId: string, placement: Placement) {
    let moved = false
    updatePreferences(key, ({ pins }) => {
      const source = pins.findIndex(
        (pin) => pin.id === id && pin.placement === placement
      )
      const target = pins.findIndex(
        (pin) => pin.id === targetId && pin.placement === placement
      )
      if (source < 0 || target < 0 || source === target) return
      // 落点是目标原来的位置。向下移到其后，向上移到其前。
      pins.splice(target, 0, ...pins.splice(source, 1))
      moved = true
    })
    return moved
  }
  function home(id: string | null) {
    updatePreferences(key, (draft) => {
      draft.home = id
    })
  }
  return {
    ...data,
    place,
    moveTo,
    setHome: home,
    temporary: volatile.has(key),
  }
}
