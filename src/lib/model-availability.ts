"use client"

import { useSyncExternalStore } from "react"
import {
  getModelAvailability,
  setModelAvailability,
  type GatewayModelKind,
  type ModelAvailabilityPayload,
} from "@/lib/api"

export type { GatewayModelKind, ModelAvailabilityPayload }

const EMPTY: ModelAvailabilityPayload = {
  disabled: { chat: [], image: [], video: [] },
  auto: { chat: false, image: false, video: false },
  defaults: { chat: null, image: null, video: null },
}

const subscribers = new Set<() => void>()
let state: ModelAvailabilityPayload = EMPTY
// 单独记「停用集合」的索引，选择器每次渲染都要按模型逐个判断。
let disabledIndex: Record<GatewayModelKind, Set<string>> = {
  chat: new Set(),
  image: new Set(),
  video: new Set(),
}
let loading: Promise<ModelAvailabilityPayload> | null = null

function apply(next: ModelAvailabilityPayload) {
  state = next
  disabledIndex = {
    chat: new Set(next.disabled.chat.map((id) => id.toLowerCase())),
    image: new Set(next.disabled.image.map((id) => id.toLowerCase())),
    video: new Set(next.disabled.video.map((id) => id.toLowerCase())),
  }
  subscribers.forEach((notify) => notify())
}

function subscribe(notify: () => void) {
  subscribers.add(notify)
  return () => {
    subscribers.delete(notify)
  }
}

/** 同步读当前快照；未加载完成时按「全部启用」返回，避免把选择器清空。 */
export function getModelAvailabilitySnapshot(): ModelAvailabilityPayload {
  return state
}

export function modelEnabled(kind: GatewayModelKind, id: string): boolean {
  if (state.auto[kind]) return true
  return !disabledIndex[kind].has(id.trim().toLowerCase())
}

/**
 * 实际生效的默认模型。指定了但已被停用的默认值等同于「自动选择」，
 * 与 Rust 侧 `effective_default` 口径一致。
 */
export function defaultModelFor(kind: GatewayModelKind): string | null {
  const id = state.defaults[kind]
  if (!id) return null
  return modelEnabled(kind, id) ? id : null
}

export function loadModelAvailability(): Promise<ModelAvailabilityPayload> {
  if (loading) return loading
  loading = getModelAvailability()
    .then((settings) => {
      apply(settings)
      return settings
    })
    .catch((error) => {
      // 读失败沿用当前快照：宁可少过滤，也不能让选择器变空。
      console.warn("[ModelAvailability] 读取模型可用性失败", error)
      return state
    })
    .finally(() => {
      loading = null
    })
  return loading
}

export async function saveModelAvailability(
  next: ModelAvailabilityPayload
): Promise<ModelAvailabilityPayload> {
  const saved = await setModelAvailability(next)
  apply(saved)
  return saved
}

export function useModelAvailability(): ModelAvailabilityPayload {
  return useSyncExternalStore(
    subscribe,
    () => state,
    () => EMPTY
  )
}
