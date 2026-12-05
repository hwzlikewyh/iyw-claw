"use client"

import { useEffect, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { useTabStore } from "@/stores/tab-store"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import { useAuxPanelContext } from "@/contexts/aux-panel-context"
import { useInteractivePage } from "@/contexts/interactive-page-context"
import { preparePluginUse, type PluginUseContext } from "@/lib/plugin-use"
import type { PluginRecoveryReview } from "@/lib/plugin-recovery"
import {
  nativePluginWindowView,
  postNativePluginWindow,
} from "@/lib/native-plugin-window"
import { useWorkspaceActions } from "@/contexts/workspace-context"
import { useTerminalContext } from "@/contexts/terminal-context"
import {
  deferComposerPlugin,
  selectComposerPlugin,
} from "@/lib/plugin-composer-context"
import {
  OPENFILM_STUDIO_APP_KEY,
  isPluginPanelVisibleForConversation,
  readPluginPanels,
  type PluginPanelChoice,
} from "@/lib/plugin-panel"
import { onPluginApplicationOpen } from "@/lib/plugin-preparation-events"
import { getTransport } from "@/lib/transport"
import {
  bindDraftPluginContext,
  draftPluginContext,
  prepareDraftPluginContext,
} from "@/lib/plugin-draft-context"
import { toErrorMessage } from "@/lib/app-error"
import { toast } from "sonner"
import type { PluginPreparation } from "@/lib/plugin-preparation"
import type { usePluginPanelTabs } from "./use-plugin-panel-tabs"

type Tabs = ReturnType<typeof usePluginPanelTabs>
export interface PluginLaunchSetup {
  app: PluginPanelChoice
  conversationId: number
  current: () => boolean
  state: "blocked" | "configuration_required"
  recovery?: PluginRecoveryReview
}
interface PluginOpenContext {
  tabId: string | null
  transport: ReturnType<typeof getTransport>
  current: () => boolean
  page: ReturnType<typeof useInteractivePage>
  tabs: Pick<Tabs, "open">
  stateMessage: (state: PluginPreparation["state"]) => string
  unavailable: string
  openPreparation: (setup: PluginLaunchSetup) => void
}

export function useInstalledPluginOpen(tabs: Tabs) {
  const t = useTranslations("PluginPreparation")
  const route = useWorkbenchRoute()
  const [setup, setSetup] = useState<PluginLaunchSetup | null>(null)
  useEffect(
    () =>
      useTabStore.subscribe((next, previous) => {
        if (next.activeTabId !== previous.activeTabId) setSetup(null)
      }),
    []
  )
  const { setOpen, setActiveTab } = useAuxPanelContext()
  const { activateConversationPane } = useWorkspaceActions()
  const terminal = useTerminalContext()
  const page = useInteractivePage()
  const state = useOpenState(tabs)
  const showPanel = (id?: string) => {
    route.openConversations()
    activateConversationPane()
    if (terminal.isOpen) terminal.toggle()
    if (id) setActiveTab(`app:${id}`)
    setOpen(true)
  }
  const open = async (app: PluginPanelChoice) => {
    const tabId = useTabStore.getState().activeTabId
    if (!tabId || !app.appKey.trim()) return
    const transport = getTransport()
    const sourceTab = useTabStore
      .getState()
      .tabs.find((tab) => tab.id === tabId)
    const existing = state.latest.current.tabs.find(
      (tab) =>
        tab.pluginSlug === app.pluginSlug &&
        tab.appKey === app.appKey &&
        isPluginPanelVisibleForConversation(
          tab,
          sourceTab?.conversationId ?? null
        )
    )
    if (existing) {
      page.closePanel()
      showPanel(existing.id)
      return
    }
    if (state.running.current) return
    // 编辑器需要正式会话编号；由原生宿主准备空会话并保留输入，无需先发送消息。
    if (
      sourceTab &&
      sourceTab.conversationId == null &&
      app.appKey === "app-editor-open-editor" &&
      nativePluginWindowView()
    ) {
      deferComposerPlugin(tabId, app)
      postNativePluginWindow("prepareEditor", {
        slug: app.pluginSlug,
        version: app.version,
      })
      return
    }
    const current = () =>
      state.alive.current &&
      getTransport() === transport &&
      useTabStore.getState().activeTabId === tabId &&
      useTabStore
        .getState()
        .tabs.some(
          (tab) =>
            tab.id === tabId &&
            (sourceTab?.conversationId == null ||
              tab.conversationId === sourceTab.conversationId) &&
            tab.agentType === sourceTab?.agentType &&
            tab.isChat === sourceTab?.isChat &&
            (tab.folderId === sourceTab?.folderId ||
              (sourceTab?.isChat &&
                sourceTab.conversationId == null &&
                tab.conversationId != null &&
                (tab.workingDir === draftPluginContext(tabId)?.directory ||
                  (new URLSearchParams(location.search).get("nativeDraft") ===
                    "1" &&
                    !sourceTab.workingDir)))) &&
            (!sourceTab?.workingDir || tab.workingDir === sourceTab.workingDir)
        )
    state.running.current = true
    state.setBusy(true)
    state.setError("")
    state.setOpeningApp({
      app,
      tabId,
      conversationId: sourceTab?.conversationId ?? null,
    })
    showPanel()
    try {
      if (sourceTab?.conversationId != null) await bindDraftPluginContext(tabId)
      await openPluginChoice(app, {
        tabId,
        transport,
        current,
        page,
        tabs: {
          open: (choice, conversation) =>
            state.latest.current.open(choice, conversation),
        },
        stateMessage: (value) => t(`state.${value}`),
        unavailable: t("unavailable"),
        openPreparation: setSetup,
      })
    } catch (cause) {
      if (current()) {
        state.setError(toErrorMessage(cause))
        toast.error(toErrorMessage(cause))
      }
      logFailure(app.pluginSlug, cause)
    } finally {
      state.running.current = false
      state.setOpeningApp(null)
      if (state.alive.current) state.setBusy(false)
    }
  }
  usePluginOpenRequests(open)
  return {
    open,
    setup: setup?.current() ? setup : null,
    closeSetup: () => setSetup(null),
    busy: state.busy,
    error: state.error,
    openingApp: state.openingApp,
  }
}

async function openPluginChoice(
  app: PluginPanelChoice,
  context: PluginOpenContext
) {
  context.page.closePanel()
  if (!context.current()) return
  if (app.appKey === OPENFILM_STUDIO_APP_KEY) {
    if (!context.tabId) return
    const conversationId = context.tabId
      ? (useTabStore.getState().tabs.find((tab) => tab.id === context.tabId)
          ?.conversationId ?? null)
      : null
    if (context.tabId) {
      if (conversationId == null) deferComposerPlugin(context.tabId, app)
      else selectComposerPlugin(context.tabId, app)
    }
    const target =
      conversationId ?? (await prepareDraftPluginContext(context.tabId))
    if (!context.current()) return
    await context.tabs.open(app, target)
    return
  }
  if (!context.tabId) return
  const tab = useTabStore
    .getState()
    .tabs.find((item) => item.id === context.tabId)
  if (!tab) return
  if (tab.conversationId == null) {
    deferComposerPlugin(context.tabId, app)
  }
  await openPreparedApp(
    app,
    {
      tabId: context.tabId,
      transport: context.transport,
      current: context.current,
    },
    {
      open: (choice, id) => context.tabs.open(choice, id),
      stateMessage: context.stateMessage,
      unavailable: context.unavailable,
      openPreparation: context.openPreparation,
    }
  )
}

function useOpenState(tabs: Tabs) {
  const [openingApp, setOpeningApp] = useState<{
    app: PluginPanelChoice
    tabId: string
    conversationId: number | null
  } | null>(null)
  const [busy, setBusy] = useState(false),
    [error, setError] = useState("")
  const latest = useRef(tabs),
    alive = useRef(true),
    running = useRef(false)
  useEffect(() => {
    latest.current = tabs
  })
  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])
  return {
    busy,
    error,
    setBusy,
    setError,
    latest,
    alive,
    running,
    openingApp,
    setOpeningApp,
  }
}

function usePluginOpenRequests(
  open: (app: PluginPanelChoice) => Promise<void>
) {
  const latest = useRef(open)
  useEffect(() => {
    latest.current = open
  })
  useEffect(() => {
    let alive = true
    let queue = Promise.resolve()
    let last: {
      key: string
      transport: ReturnType<typeof getTransport>
    } | null = null
    const stop = onPluginApplicationOpen((app) => {
      const tab = useTabStore.getState().activeTabId
      const transport = getTransport()
      const key = JSON.stringify([tab, app.pluginId, app.appKey, app.version])
      if (last?.key === key && last.transport === transport) return
      const request = { key, transport }
      last = request
      queue = queue
        .then(async () => {
          if (
            alive &&
            useTabStore.getState().activeTabId === tab &&
            getTransport() === transport
          )
            await latest.current(app)
        })
        .catch((cause) => logFailure(app.pluginSlug, cause))
        .finally(() => {
          if (last === request) last = null
        })
    })
    return () => {
      alive = false
      last = null
      stop()
    }
  }, [])
}

async function openPreparedApp(
  app: PluginPanelChoice,
  context: PluginUseContext,
  options: {
    open: Tabs["open"]
    stateMessage: (state: PluginPreparation["state"]) => string
    unavailable: string
    openPreparation: (setup: PluginLaunchSetup) => void
  }
) {
  const ready = await preparePluginUse(
    { id: app.pluginId, version: app.version, label: app.label },
    context,
    "open"
  )
  if (!ready || !context.current()) return
  if (
    ready.view.state === "blocked" ||
    ready.view.state === "configuration_required"
  ) {
    options.openPreparation({
      app,
      conversationId: ready.conversationId,
      current: context.current,
      state: ready.view.state,
      recovery: ready.recovery,
    })
    return
  }
  if (ready.view.state !== "unchecked")
    throw Error(options.stateMessage(ready.view.state))
  const choices = await readPluginPanels(
    ready.conversationId,
    context.transport
  )
  if (!context.current()) return
  const choice = choices.find(
    (entry) =>
      entry.pluginSlug === app.pluginSlug && entry.appKey === app.appKey
  )
  if (!choice || choice.state !== "available") throw Error(options.unavailable)
  const tab = useTabStore
    .getState()
    .tabs.find((item) => item.id === context.tabId)
  if (tab?.conversationId == null) deferComposerPlugin(context.tabId, choice)
  else selectComposerPlugin(context.tabId, choice)
  await options.open(choice, ready.conversationId)
}

function logFailure(plugin: string, cause: unknown) {
  console.error("[plugin-use] open failed", {
    plugin,
    error: toErrorMessage(cause),
  })
}
