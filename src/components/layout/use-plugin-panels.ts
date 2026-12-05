"use client"

import { useEffect, useRef } from "react"
import {
  watchDraftPluginContexts,
  releaseDraftPluginContexts,
} from "@/lib/plugin-draft-context"
import { useTabStore } from "@/contexts/tab-context"
import { useAuxPanelContext } from "@/contexts/aux-panel-context"
import { isPluginPanelVisibleForConversation } from "@/lib/plugin-panel"
import { useConversationPluginPanel } from "./use-conversation-plugin-panel"
import { usePluginPanelRegistrySync } from "./use-plugin-panel-registry-sync"
import { usePluginPanelChoices } from "./use-plugin-panel-choices"
import { usePluginPanelTabs } from "./use-plugin-panel-tabs"
import { usePluginPanelUpdates } from "./use-plugin-panel-updates"
import { useInstalledPluginOpen } from "./use-installed-plugin-open"
import { useNativePluginOpen } from "./use-native-plugin-open"
import { usePluginPanelRetry } from "./use-plugin-panel-retry"
import { toast } from "sonner"
import { useConversationPanelTransfer } from "./use-conversation-panel-transfer"
import { notifySkillMarketInstallationsChanged } from "@/lib/skill-market-installation-events"
export type { PluginPanelTab } from "./use-plugin-panel-tabs"

export function usePluginPanels() {
  const tabId = useTabStore((store) => store.activeTabId)
  const generation = useRef({ value: 0 })
  useEffect(() => {
    const lifecycle = generation.current
    const current = ++lifecycle.value
    const stop = watchDraftPluginContexts()
    return () => {
      stop()
      queueMicrotask(() => {
        if (lifecycle.value === current) releaseDraftPluginContexts()
      })
    }
  }, [])
  const conversationId = useTabStore(
    (store) =>
      store.tabs.find((tab) => tab.id === store.activeTabId)?.conversationId ??
      null
  )
  const conversations = useTabStore((store) =>
    [
      ...new Set(
        store.tabs.flatMap((tab) => [
          tab.id,
          ...(tab.conversationId ? [String(tab.conversationId)] : []),
        ])
      ),
    ]
      .sort()
      .join(",")
  )
  const tabs = usePluginPanelTabs(conversationId, conversations)
  useConversationPluginPanel(tabId, tabs.tabs)
  usePluginPanelRegistrySync(tabs.tabs)
  useConversationPanelTransfer(tabs, conversationId)
  const catalog = usePluginPanelChoices(conversationId, tabs.transport)
  const { isOpen, activeTab } = useAuxPanelContext()
  const visible =
    isOpen &&
    tabs.tabs.some(
      (tab) =>
        `app:${tab.id}` === activeTab &&
        isPluginPanelVisibleForConversation(tab, conversationId)
    )
  const updates = usePluginPanelUpdates(
    tabs.tabs,
    tabs.transport,
    visible ? activeTab : null
  )
  const selection = useInstalledPluginOpen(tabs)
  useNativePluginOpen({ tabId, ...catalog, open: selection.open })
  const resumed = useRef(false)
  useEffect(() => {
    if (resumed.current || !conversationId || !catalog.choices.length) return
    const query = new URLSearchParams(location.search)
    if (query.get("conversation") !== String(conversationId)) return
    const slug = query.get("openEditor")
    if (!slug) return
    resumed.current = true
    const app = catalog.choices.find(
      (item) =>
        item.pluginSlug === slug &&
        item.version === query.get("editorVersion") &&
        item.appKey === "app-editor-open-editor"
    )
    if (app) void selection.open(app)
    else toast.error("编辑器安装状态已变化，请刷新插件列表")
  }, [catalog.choices, conversationId, selection])
  const retry = usePluginPanelRetry({
    tabs: tabs.tabs,
    close: tabs.close,
    transport: tabs.transport,
    onError: (message) => toast.error(message),
  })
  return {
    ...tabs,
    ...catalog,
    refresh: notifySkillMarketInstallationsChanged,
    updates,
    conversationId,
    tabId,
    open: selection.open,
    setup: selection.setup,
    closeSetup: selection.closeSetup,
    retry,
    openingApp: tabs.openingApp ?? selection.openingApp,
    busy: tabs.busy || selection.busy,
    error: selection.error || tabs.error || catalog.catalogError,
  }
}
