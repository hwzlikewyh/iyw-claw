"use client"

import { useSyncExternalStore } from "react"
import { invoke } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import type { BrandPolicy } from "./brand"

const brand = typeof window === "undefined" ? undefined : window.__IYW_BRAND__
const subscribers = new Set<() => void>()
const allowAll = (_key: string) => true
let visible = allowAll
let revision = ""
function apply(policy?: BrandPolicy | null) {
  if (
    !policy ||
    policy.brandId !== brand?.brandId ||
    !/^[1-9][0-9]{0,18}$/.test(policy.revisionId) ||
    !Array.isArray(policy.hiddenFeatures)
  )
    return
  const next = policy.revisionId
  if (
    next.length < revision.length ||
    (next.length === revision.length && next <= revision)
  )
    return
  revision = next
  const hidden = new Set(policy.hiddenFeatures)
  visible = (key) => !hidden.has(key) && !hidden.has(key.split(".")[0])
  subscribers.forEach((notify) => notify())
}
apply(brand?.policy)
export function brandVisible(key: string) {
  return visible(key)
}
function subscribe(notify: () => void) {
  subscribers.add(notify)
  return () => {
    subscribers.delete(notify)
  }
}
export function useBrandVisibility() {
  return useSyncExternalStore(
    subscribe,
    () => visible,
    () => allowAll
  )
}

export function syncBrandVisibility() {
  if (!brand) return
  let active = true
  const receive = (policy: BrandPolicy | null) => {
    if (active) apply(policy)
  }
  const refresh = () => {
    void invoke<BrandPolicy | null>("refresh_brand_policy")
      .then(receive)
      .catch((error) => console.warn("[brand] 同步品牌配置失败", error))
  }
  const watching = listen<BrandPolicy>("brand-policy-changed", (event) =>
    receive(event.payload)
  )
  void watching
    .then(async () => {
      if (!active) return
      receive(await invoke<BrandPolicy | null>("current_brand_policy"))
      if (active) refresh()
    })
    .catch((error) => console.warn("[brand] 读取品牌配置失败", error))
  window.addEventListener("online", refresh)
  return () => {
    active = false
    window.removeEventListener("online", refresh)
    void watching.then((off) => off()).catch(() => {})
  }
}
