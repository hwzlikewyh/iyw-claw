"use client"

import { useEffect, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { useTabStore } from "@/contexts/tab-context"
import { getTransport } from "@/lib/transport"
import { toErrorMessage } from "@/lib/app-error"
import {
  preparePluginUse,
  preparePluginSkills,
  type PluginUseContext,
} from "@/lib/plugin-use"
import { readPluginPanels } from "@/lib/plugin-panel"
import {
  deferComposerPlugin,
  selectComposerPlugin,
} from "@/lib/plugin-composer-context"
import { requestPluginApplicationOpen } from "@/lib/plugin-preparation-events"
import type { PluginPreparation } from "@/lib/plugin-preparation"
import type { ComposerPluginChoice } from "@/lib/composer-plugins"
import { usePluginMarketNavigation } from "@/components/layout/use-plugin-market-navigation"

export function useComposerPluginSelection(input: {
  scopeKey: string
  tabId: string | null
  onSelect: (choice: ComposerPluginChoice, instruction: string) => void
}) {
  const t = useTranslations("ComposerPlugins")
  const preparation = useTranslations("PluginPreparation")
  const navigation = usePluginMarketNavigation()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState("")
  const latest = useRef(input),
    alive = useRef(true),
    running = useRef(false)
  latest.current = input
  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])
  const select = async (choice: ComposerPluginChoice) => {
    if (running.current || !input.tabId) return false
    running.current = true
    setBusy(true)
    setError("")
    const transport = getTransport(),
      scope = input.scopeKey
    const current = () =>
      alive.current &&
      latest.current.scopeKey === scope &&
      getTransport() === transport &&
      useTabStore.getState().activeTabId === input.tabId
    const context = { tabId: input.tabId, transport, current }
    try {
      const result = await prepareSelection(choice, context, {
        stateMessage: (state) => preparation(`state.${state}`),
        openPreparation: navigation.openPlugin,
      })
      if (!result || !current()) return false
      const { selected, apps } = result
      const tab = useTabStore
        .getState()
        .tabs.find((item) => item.id === context.tabId)
      const selectPlugin =
        tab?.conversationId == null ? deferComposerPlugin : selectComposerPlugin
      selectPlugin(context.tabId, {
        pluginId: selected.id,
        pluginSlug: selected.slug,
        skillIds: selected.skills.map((skill) => skill.id),
        version: selected.version,
        label: selected.label,
        appKey: "",
        state: tab?.conversationId == null ? "context_required" : "available",
      })
      input.onSelect(selected, t("usePrompt", { name: selected.label }))
      const app = apps.find(
        (item) => item.pluginId === choice.id && item.state === "available"
      )
      if (app) requestPluginApplicationOpen(app)
      return true
    } catch (cause) {
      if (current()) setError(toErrorMessage(cause))
      console.error("[plugin-use] selection failed", {
        plugin: choice.slug,
        error: toErrorMessage(cause),
      })
      return false
    } finally {
      running.current = false
      if (alive.current) setBusy(false)
    }
  }
  return { busy, error, select }
}

async function prepareSelection(
  choice: ComposerPluginChoice,
  context: PluginUseContext,
  options: {
    stateMessage: (state: PluginPreparation["state"]) => string
    openPreparation: (slug: string) => void
  }
) {
  const tab = useTabStore
    .getState()
    .tabs.find((item) => item.id === context.tabId)
  if (!tab || !context.current()) return null
  if (tab.conversationId == null) return { selected: choice, apps: [] }
  const ready = await preparePluginUse(choice, context)
  if (!ready || !context.current()) return null
  if (
    ready.view.state === "blocked" ||
    ready.view.state === "configuration_required"
  ) {
    options.openPreparation(choice.slug)
    return null
  }
  if (!["unchecked", "legacy"].includes(ready.view.state))
    throw Error(options.stateMessage(ready.view.state))
  const selected = await preparePluginSkills(choice, context)
  if (!selected || !context.current()) return null
  const apps = await readPluginPanels(ready.conversationId, context.transport)
  return { selected, apps }
}
