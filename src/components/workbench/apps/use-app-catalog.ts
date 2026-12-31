"use client"

import { useEffect, useState } from "react"
import { appEntry, type AppEntry } from "./entries"
import { getTransport } from "@/lib/transport"
import { isRetiredPluginSlug, readPluginPanels } from "@/lib/plugin-panel"
import { onSkillMarketInstallationsChanged } from "@/lib/skill-market-installation-events"
import { onPluginPreparation } from "@/lib/plugin-preparation-events"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { usePluginPresentation } from "@/components/layout/plugin-presentation"

type Catalog = { scope: string; items: AppEntry[]; failed: boolean }
const REVALIDATE_MS = 4 * 60 * 1000
const EMPTY: AppEntry[] = []

async function loadCatalog() {
  const choices = await readPluginPanels(null)
  return choices.flatMap((choice) => {
    const entry = appEntry(choice)
    return entry && !isRetiredPluginSlug(choice.pluginSlug) ? [entry] : []
  })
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
      const items = await loadCatalog()
      if (current()) change({ scope, items, failed: false })
    } catch {
      if (!current()) return
      change({ scope, items: EMPTY, failed: true })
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
  const apps = ready
    ? result.items.map((item) => {
        const presentation = metadata.get(item.app.pluginSlug)
        return presentation && item.app.label === item.app.pluginSlug
          ? { ...item, label: presentation.label }
          : item
      })
    : EMPTY
  return {
    apps,
    loading: !!scope && !ready,
    failed: ready && result.failed,
    allowed: !!scope,
  }
}
