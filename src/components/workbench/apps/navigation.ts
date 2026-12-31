"use client"

import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react"
import { toast } from "sonner"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { useSidebarContext } from "@/contexts/sidebar-context"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import { useAuxPanelContext } from "@/contexts/aux-panel-context"
import { useIsMobile } from "@/hooks/use-mobile"
import { brandVisible } from "@/lib/brand-visibility"
import { prefersPluginWindow } from "@/lib/plugin-panel-window"
import { toErrorMessage } from "@/lib/app-error"
import type { BotProfile } from "@/lib/types"
import { useTabStore } from "@/stores/tab-store"
import { activateSession } from "./session"
import { touchProject } from "./project"
import { readPreferences } from "./preferences"
import { sameApp, type AppEntry } from "./entries"

export type Dialog =
  | { kind: "settings" }
  | { kind: "project"; id?: string }
  | { kind: "exit" | "choose" | "notes"; id: string }
  | null
export type Dock = { kind: "assistant" | "group"; wide: boolean } | null
export type Launch = {
  entry: AppEntry
  tabId: string
  scope: string
  automatic: boolean
}
const active = () => useTabStore.getState().activeTabId

function usePaneNavigation() {
  const { routeId, openConversations } = useWorkbenchRoute()
  const groups = useBotGroups()
  const sidebar = useSidebarContext()
  const mobile = useIsMobile()
  const [showBots, setBots] = useState(false)
  const section = groups.active
    ? "groups"
    : showBots && groups.enabled && routeId === "conversations"
      ? "bots"
      : "work"
  const reveal = () => {
    if (!sidebar.isOpen) sidebar.toggle()
  }
  const hideSheet = () => {
    if (mobile && sidebar.isOpen) sidebar.toggle()
  }
  function select(section: "work" | "bots" | "groups") {
    setBots(section === "bots")
    if (section === "groups") groups.open()
    else openConversations()
    if (!mobile || section !== "groups") reveal()
  }
  return {
    section,
    select,
    setBots,
    hideSheet,
    groupsEnabled: groups.enabled,
    routeId,
    openConversations,
  }
}

function useLaunchState(scope: string) {
  const [value, setLaunch] = useState<Launch | null>(null)
  const [dock, setDock] = useState<Dock>(null)
  const [dialog, setDialog] = useState<Dialog>(null)
  const [owner, setOwner] = useState(scope)
  const counter = useRef({ revision: 0 })
  const lastWork = useRef<string | null>(null)
  const currentTab = useTabStore((s) => s.activeTabId)
  const cancel = useCallback(() => {
    counter.current.revision++
    setLaunch(null)
    setDock(null)
  }, [])
  if (owner !== scope) {
    setOwner(scope)
    setDialog(null)
    setLaunch(null)
    setDock(null)
  }
  useLayoutEffect(() => {
    lastWork.current = null
    const lifecycle = counter.current
    return () => {
      lifecycle.revision++
    }
  }, [scope])
  useLayoutEffect(() => {
    if (!value) return
    return useTabStore.subscribe(({ activeTabId }, previous) => {
      if (previous.activeTabId !== value.tabId || activeTabId === value.tabId)
        return
      setLaunch((item) => (item === value ? null : item))
      setDock(null)
    })
  }, [value])
  const launch =
    value?.scope === scope && value.tabId === currentTab ? value : null
  return {
    launch,
    setLaunch,
    counter,
    cancel,
    lastWork,
    dock,
    setDock,
    dialog,
    setDialog,
  }
}

type State = ReturnType<typeof useLaunchState> &
  ReturnType<typeof usePaneNavigation>

function begin(state: State) {
  if (!state.launch && state.section === "work")
    state.lastWork.current = active()
  // 等会话解析成功再切换视图。读取失败时保留当前项目和输入。
  const request = ++state.counter.current.revision
  return {
    current: () => state.counter.current.revision === request,
  }
}

function canOpen(scope: string, entry: AppEntry, state: State) {
  if (!scope || !brandVisible("aux-panel") || !brandVisible("skills"))
    return false
  if (entry.mode !== "project" || entry.project) return true
  if (brandVisible("projects.add"))
    state.setDialog({ kind: "project", id: entry.id })
  return false
}

function activation(scope: string, state: State) {
  async function openEntry(entry: AppEntry, automatic = false) {
    if (!canOpen(scope, entry, state)) return
    const { current } = begin(state)
    if (
      state.launch?.entry.id === entry.id &&
      state.launch.tabId === active()
    ) {
      state.setDialog(null)
      return
    }
    try {
      const tabId =
        entry.mode === "page"
          ? active()
          : await activateSession(scope, entry, current)
      if (!current() || !tabId || active() !== tabId) return
      touchProject(scope, entry)
      state.setDock(null)
      state.setDialog(null)
      state.setBots(false)
      state.openConversations()
      state.hideSheet()
      state.setLaunch({ scope, tabId, entry, automatic })
    } catch (cause) {
      if (current()) toast.error(toErrorMessage(cause))
    }
  }
  async function chat(bot: BotProfile) {
    if (!bot.enabled || !scope || !brandVisible("bot-groups")) return
    const { current } = begin(state)
    try {
      const target = {
        id: `bot:${bot.id}`,
        label: bot.name,
        agent: bot.agentType,
      }
      if (!(await activateSession(scope, target, current)) || !current()) return
      state.cancel()
      state.openConversations()
      state.setBots(true)
      state.hideSheet()
    } catch (cause) {
      if (current()) toast.error(toErrorMessage(cause))
    }
  }
  return { openEntry, chat }
}

function restoreSection(
  scope: string,
  target: "work" | "bots",
  last: string | null
) {
  const store = useTabStore.getState()
  const bindings = Object.entries(readPreferences(scope).bindings)
  const rows = store.tabs.map((tab) => {
    const item = bindings.find(([, binding]) =>
      binding.conversation
        ? binding.conversation === tab.conversationId &&
          binding.folder === tab.folderId
        : binding.tab === tab.id
    )
    return { id: tab.id, entry: item?.[0] }
  })
  const bot =
    target === "bots" &&
    rows
      .slice()
      .reverse()
      .find((row) => row.entry?.startsWith("bot:"))
  const work =
    rows.find((row) => !row.entry && row.id === last) ??
    rows.find((row) => !row.entry)
  const next = bot || work
  if (next) store.switchTab(next.id)
  else store.openChatModeTab()
}

export function useNavigation(scope: string, entries: Map<string, AppEntry>) {
  const state = { ...useLaunchState(scope), ...usePaneNavigation() }
  const { setOpen } = useAuxPanelContext()
  const { launch, routeId, cancel, section } = state
  const start = activation(scope, state)
  const entry = launch && entries.get(launch.entry.id)
  const valid =
    !!entry &&
    sameApp(entry.app, launch.entry.app) &&
    routeId === "conversations"
  useEffect(() => {
    if (!launch || valid) return
    cancel()
    setOpen(false)
  }, [launch, valid, cancel, setOpen])
  function select(target: "work" | "bots" | "groups", restore = true) {
    const last = state.lastWork.current
    if (section === "work" && !launch && target !== "work")
      state.lastWork.current = active()
    if (launch) setOpen(false)
    cancel()
    if (restore && target !== "groups" && (launch || target !== section))
      restoreSection(scope, target, last)
    state.select(target)
  }
  return {
    routeId,
    chat: start.chat,
    openEntry: start.openEntry,
    section,
    select,
    cancel,
    dialog: state.dialog,
    setDialog: state.setDialog,
    launch: valid ? launch : null,
    full: valid && !prefersPluginWindow(entry.app),
    dock:
      !state.groupsEnabled && state.dock?.kind === "group" ? null : state.dock,
    setDock: state.setDock,
  }
}
