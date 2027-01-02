"use client"

import { useEffect, useState } from "react"
import { appEntry, type AppEntry } from "./entries"
import { legacyPageUpdate } from "./legacy-pages"
import { getTransport } from "@/lib/transport"
import {
  isRetiredPluginSlug,
  readPluginPanels,
  type PluginPanelChoice,
} from "@/lib/plugin-panel"
import { onSkillMarketInstallationsChanged } from "@/lib/skill-market-installation-events"
import { onPluginPreparation } from "@/lib/plugin-preparation-events"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { usePluginPresentation } from "@/components/layout/plugin-presentation"

type Catalog = {
  scope: string
  items: AppEntry[]
  updates: NonNullable<ReturnType<typeof legacyPageUpdate>>[]
  failed: boolean
}
const REVALIDATE_MS = 4 * 60 * 1000
const EMPTY: AppEntry[] = []

async function loadCatalog() {
  const choices = await readPluginPanels(null)
  const items: AppEntry[] = []
  const updates: Catalog["updates"] = []
  for (const choice of choices) {
    if (isRetiredPluginSlug(choice.pluginSlug)) continue
    const entry = appEntry(choice)
    if (entry) items.push(entry)
    else {
      const update = legacyPageUpdate(choice)
      if (update) updates.push(update)
    }
  }
  return { items, updates }
}

function watchCatalog(scope: string, change: (value: Catalog) => void) {
  const transport = getTransport()
  let revision = 0,
    alive = true
  const reload = async () => {
    const request = ++revision
    const current = () =>
      alive && request === revision && transport === getTransport()
    try {
      const catalog = await loadCatalog()
      if (current()) change({ scope, ...catalog, failed: false })
    } catch {
      if (!current()) return
      change({ scope, items: EMPTY, updates: [], failed: true })
      console.warn("[workbench] could not refresh authorized app catalog")
    }
  }
  const refresh = () => {
    if (!document.hidden) void reload()
  }
  const timer = setInterval(refresh, REVALIDATE_MS)
  const installs = onSkillMarketInstallationsChanged(reload)
  const prepared = onPluginPreparation(reload)
  const reconnected = transport.onReconnect?.(reload)
  window.addEventListener("focus", refresh)
  void reload()
  return () => {
    alive = false
    clearInterval(timer)
    window.removeEventListener("focus", refresh)
    reconnected?.()
    installs()
    prepared()
  }
}

export function useAppCatalog(key: string) {
  const visible = useBrandVisibility()
  const metadata = usePluginPresentation()
  const scope = visible("aux-panel") && visible("skills") ? key : ""
  const [result, setResult] = useState<Catalog>()
  useEffect(() => (scope ? watchCatalog(scope, setResult) : undefined), [scope])
  const ready = result?.scope === scope
  const labelFor = (app: PluginPanelChoice) =>
    app.label === app.pluginSlug
      ? (metadata.get(app.pluginSlug)?.label ?? app.label)
      : app.label
  const apps = ready
    ? result.items.map((item) => {
        const label = labelFor(item.app)
        return label === item.label ? item : { ...item, label }
      })
    : EMPTY
  const updates = ready
    ? result.updates.map((item) => ({
        ...item,
        app: { ...item.app, label: labelFor(item.app) },
      }))
    : []
  return {
    apps,
    updates,
    loading: !!scope && !ready,
    failed: ready && result.failed,
    allowed: !!scope,
  }
}
