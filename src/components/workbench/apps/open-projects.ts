"use client"

import { useMemo, useSyncExternalStore } from "react"
import type {
  PluginPanelTab,
  usePluginPanels,
} from "@/components/layout/use-plugin-panels"
import { draftPluginTab } from "@/lib/plugin-draft-context"
import { useTabStore, type TabItem } from "@/stores/tab-store"
import type { AppEntry } from "./entries"
import type { Binding } from "./preferences"
import { projectInputs } from "./project-chat"

type Panels = ReturnType<typeof usePluginPanels>
const none: PluginPanelTab[] = []

// 面板仍归 AuxWorkspace 管理。项目菜单只观察已挂载的实例，不复制或重新请求插件。
function panelSource(scope: string) {
  let host: Panels | null = null
  const listeners = new Set<() => void>()
  return {
    inputs: projectInputs(),
    current: () => (scope ? host : null),
    snapshot: () => host?.tabs ?? none,
    publish(value: Panels | null) {
      const changed = host?.tabs !== value?.tabs
      host = value
      if (changed) listeners.forEach((listener) => listener())
    },
    subscribe(listener: () => void) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
  }
}

export function usePanelSource(scope: string) {
  return useMemo(() => panelSource(scope), [scope])
}

export function ownsPanel(tab: TabItem, panel: PluginPanelTab) {
  const id = panel.conversationId
  if (id == null) return false
  return id < 0 ? draftPluginTab(id) === tab.id : id === tab.conversationId
}

export function boundProjectTab(
  entry: AppEntry,
  binding: Binding | undefined,
  tabs: TabItem[]
) {
  if (!entry.project || !binding || binding.folder !== entry.project.folderId)
    return
  return tabs.find(
    (tab) =>
      tab.folderId === binding.folder &&
      (binding.conversation
        ? tab.conversationId === binding.conversation
        : tab.id === binding.tab && tab.isIndependentDraft)
  )
}

type ProjectList = {
  entries: Map<string, AppEntry>
  preferences: { bindings: Record<string, Binding> }
  panels: ReturnType<typeof usePanelSource>
}

export function useAppProjects(app: AppEntry, source: ProjectList) {
  const { panels, entries, preferences } = source
  const frames = useSyncExternalStore(
    panels.subscribe,
    panels.snapshot,
    () => none
  )
  const tabs = useTabStore((s) => s.rawTabs)
  const projects = [...entries.values()]
    .filter((item) => item.project?.appId === app.id)
    .sort((a, b) => (b.project?.visited ?? 0) - (a.project?.visited ?? 0))
  const opened = new Map<string, TabItem>()
  for (const entry of projects) {
    const tab = boundProjectTab(entry, preferences.bindings[entry.id], tabs)
    if (
      tab &&
      frames.some(
        (frame) =>
          frame.appKey === app.app.appKey &&
          frame.pluginSlug === app.app.pluginSlug &&
          ownsPanel(tab, frame)
      )
    )
      opened.set(entry.id, tab)
  }
  return { projects, opened }
}
