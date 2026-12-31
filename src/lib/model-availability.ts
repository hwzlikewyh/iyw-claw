"use client"

import { useSyncExternalStore } from "react"
import {
  getModelAvailability,
  setModelAvailability,
  type GatewayModelKind,
  type ModelAvailabilityPayload,
} from "@/lib/api"
import { getTransport, onTransportChange } from "@/lib/transport"

export type { GatewayModelKind, ModelAvailabilityPayload }

const EMPTY: ModelAvailabilityPayload = {
  disabled: { chat: [], image: [], video: [] },
  auto: { chat: false, image: false, video: false },
  defaults: { chat: null, image: null, video: null },
}

const subscribers = new Set<() => void>()
const CHANGED_EVENT = "model-availability://changed"
let stopSync: (() => void) | null = null
// 只有保存、变更通知和切换连接使旧请求失效。普通读取不能让保存回执失效。
let revision = 0
// undefined 表示尚未读取，null 表示首次读取失败，只有完整快照可以编辑。
let state: ModelAvailabilityPayload | null | undefined
// 单独记「停用集合」的索引，选择器每次渲染都要按模型逐个判断。
let disabledIndex: Record<GatewayModelKind, Set<string>> = {
  chat: new Set(),
  image: new Set(),
  video: new Set(),
}
let loading: Promise<ModelAvailabilityPayload> | null = null

function apply(next: typeof state) {
  state = next
  const disabled = next?.disabled ?? EMPTY.disabled
  disabledIndex = {
    chat: new Set(disabled.chat.map((id) => id.toLowerCase())),
    image: new Set(disabled.image.map((id) => id.toLowerCase())),
    video: new Set(disabled.video.map((id) => id.toLowerCase())),
  }
  subscribers.forEach((notify) => notify())
}

function acceptChange(next: ModelAvailabilityPayload | undefined) {
  revision++
  apply(next)
}

function startSync() {
  const transport = getTransport()
  let active = true
  const reload = () => {
    if (!active) return
    void loadModelAvailability().catch((error) => {
      console.warn("[ModelAvailability] 读取模型可用性失败", error)
    })
  }
  const reconnect = transport.onReconnect?.(reload)
  const listener = transport
    .subscribe<ModelAvailabilityPayload>(CHANGED_EVENT, (settings) => {
      if (active) acceptChange(settings)
    })
    .catch((error) => {
      console.warn("[ModelAvailability] 订阅模型设置失败", error)
    })
  // 先挂上通知再读初值，避免独立窗口恰好在订阅建立期间保存。
  void listener.then(reload)
  return () => {
    active = false
    reconnect?.()
    void listener.then((unsubscribe) => unsubscribe?.())
  }
}

function subscribe(notify: () => void) {
  subscribers.add(notify)
  stopSync ??= startSync()
  return () => {
    subscribers.delete(notify)
    if (subscribers.size === 0) {
      stopSync?.()
      stopSync = null
    }
  }
}

onTransportChange(() => {
  stopSync?.()
  loading = null
  acceptChange(undefined)
  stopSync = subscribers.size ? startSync() : null
})

/** 同步读当前快照；未加载完成时按「全部启用」返回，避免把选择器清空。 */
export function getModelAvailabilitySnapshot(): ModelAvailabilityPayload {
  return state ?? EMPTY
}

export function modelAvailabilityStatus() {
  if (state === undefined) return "loading"
  return state === null ? "failed" : "ready"
}

export function modelEnabled(kind: GatewayModelKind, id: string): boolean {
  if (state?.auto[kind]) return true
  return !disabledIndex[kind].has(id.trim().toLowerCase())
}

/**
 * 实际生效的默认模型。指定了但已被停用的默认值等同于「自动选择」，
 * 与 Rust 侧 `effective_default` 口径一致。
 */
export function defaultModelFor(kind: GatewayModelKind): string | null {
  const id = state?.defaults[kind]
  if (!id) return null
  return modelEnabled(kind, id) ? id : null
}

export function loadModelAvailability(): Promise<ModelAvailabilityPayload> {
  if (loading) return loading
  const captured = revision
  const request = getModelAvailability()
    .then((settings) => {
      // 保存回执或另一窗口的通知比先发出的读取更新。
      if (captured === revision) apply(settings)
      return getModelAvailabilitySnapshot()
    })
    .catch((error) => {
      if (captured !== revision) return getModelAvailabilitySnapshot()
      // 首次读取失败时允许会话沿用后端选择，但设置页必须收到失败，不能保存空值。
      if (state === undefined) apply(null)
      throw error
    })
    .finally(() => {
      if (loading === request) loading = null
    })
  loading = request
  return request
}

export async function saveModelAvailability(
  next: ModelAvailabilityPayload
): Promise<ModelAvailabilityPayload> {
  const captured = revision
  const saved = await setModelAvailability(next)
  if (captured === revision) acceptChange(saved)
  return saved
}

export function useModelAvailability(): ModelAvailabilityPayload {
  return (
    useSyncExternalStore(
      subscribe,
      () => state,
      () => undefined
    ) ?? EMPTY
  )
}
