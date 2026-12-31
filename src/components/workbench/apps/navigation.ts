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
import { sameApp, type AppEntry } from "./entries"

export type Dialog =
  | { kind: "settings" }
  | { kind: "project"; id?: string }
  | null
export type Launch = {
  entry: AppEntry
  tabId: string
  scope: string
  request: number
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
    mobile,
    routeId,
    openConversations,
  }
}

function useLaunchState(scope: string) {
  const [value, setLaunch] = useState<Launch | null>(null)
  const [assistant, setAssistant] = useState(false)
  const [dialog, setDialog] = useState<Dialog>(null)
  const [owner, setOwner] = useState(scope)
  const counter = useRef({ revision: 0 })
  const lastWork = useRef<string | null>(null)
  const currentTab = useTabStore((s) => s.activeTabId)
  const cancel = useCallback(() => {
    counter.current.revision++
    setLaunch(null)
    setAssistant(false)
  }, [])
  if (owner !== scope) {
    setOwner(scope)
    setDialog(null)
    setLaunch(null)
    setAssistant(false)
  }
  useLayoutEffect(() => {
    lastWork.current = null
    const lifecycle = counter.current
    return () => {
      lifecycle.revision++
    }
  }, [scope])
  useEffect(() => {
    if (!value) return
    return useTabStore.subscribe((state) => {
      if (
        state.activeTabId !== value.tabId &&
        value.request === counter.current.revision
      )
        cancel()
    })
  }, [value, cancel])
  const launch =
    value?.scope === scope && value.tabId === currentTab ? value : null
  return {
    launch,
    setLaunch,
    counter,
    cancel,
    lastWork,
    assistant,
    setAssistant,
    dialog,
    setDialog,
  }
}

type State = ReturnType<typeof useLaunchState> &
  ReturnType<typeof usePaneNavigation>

function begin(state: State) {
  if (!state.launch && state.section === "work")
    state.lastWork.current = active()
  state.cancel()
  const request = state.counter.current.revision
  return {
    request,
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
    const { request, current } = begin(state)
    try {
      const tabId =
        entry.mode === "page"
          ? active()
          : await activateSession(scope, entry, current)
      if (!current() || !tabId || active() !== tabId) return
      touchProject(scope, entry)
      state.setDialog(null)
      state.setBots(false)
      state.openConversations()
      state.hideSheet()
      state.setLaunch({ scope, tabId, entry, request, automatic })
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
      state.openConversations()
      state.setBots(true)
      state.hideSheet()
    } catch (cause) {
      if (current()) toast.error(toErrorMessage(cause))
    }
  }
  return { openEntry, chat }
}

function restoreLastWork(id: string | null) {
  const tabs = useTabStore.getState()
  if (id && tabs.tabs.some((tab) => tab.id === id)) tabs.switchTab(id)
}

export function useNavigation(scope: string, entries: Map<string, AppEntry>) {
  const state = { ...useLaunchState(scope), ...usePaneNavigation() }
  const { setOpen, isOpen } = useAuxPanelContext()
  const { launch, routeId, cancel, section } = state
  const start = activation(scope, state)
  const openEntry = (item: AppEntry, automatic = false) => {
    if (state.mobile && isOpen && (item.mode !== "project" || item.project))
      setOpen(false)
    return start.openEntry(item, automatic)
  }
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
    if (restore && target === "work" && (launch || section !== "work"))
      restoreLastWork(last)
    state.select(target)
  }
  return {
    chat: start.chat,
    openEntry,
    section,
    select,
    cancel,
    dialog: state.dialog,
    setDialog: state.setDialog,
    launch: valid ? launch : null,
    full: valid && !state.mobile && !prefersPluginWindow(entry.app),
    assistant: state.assistant,
    setAssistant: state.setAssistant,
  }
}
