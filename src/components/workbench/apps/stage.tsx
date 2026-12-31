"use client"

import {
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
} from "react"
import {
  MessageSquareText,
  MessagesSquare,
  PanelRightOpen,
  X,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { useAuxPanelContext } from "@/contexts/aux-panel-context"
import { onPluginAssistantMessage } from "@/lib/plugin-preparation-events"
import { prefersPluginWindow } from "@/lib/plugin-panel-window"
import type {
  usePluginPanels,
  PluginPanelTab,
} from "@/components/layout/use-plugin-panels"
import type { Launch } from "./navigation"
import type { PluginPreparation } from "@/lib/plugin-preparation"
import { PluginPermissionReview } from "@/components/skills/market/plugin-preparation-details"
import { useOptionalApps, useWorkbenchApps } from "./provider"

type Panels = ReturnType<typeof usePluginPanels>

type Review = {
  launch: Launch
  view: PluginPreparation
  finish: (ok: boolean) => void
}

function useReview(launch: Launch | null) {
  const [pending, set] = useState<Review | null>(null)
  const review = (view: PluginPreparation) =>
    new Promise<boolean>((resolve) => {
      if (!launch || launch.automatic) return resolve(false)
      let settled = false
      const finish = (ok: boolean) => {
        if (settled) return
        settled = true
        set((item) => (item?.launch === launch ? null : item))
        resolve(ok)
      }
      set({ launch, view, finish })
    })
  useEffect(() => {
    if (!pending) return
    if (pending.launch !== launch) {
      pending.finish(false)
      return
    }
    return () => pending.finish(false)
  }, [launch, pending])
  const prompt = pending && pending.launch === launch && (
    <PluginPermissionReview
      view={pending.view}
      enabled
      busy={false}
      error=""
      onConfirm={() => pending.finish(true)}
      onClose={() => pending.finish(false)}
    />
  )
  return { review, prompt }
}

// 等待目标标签和原生面板的恢复完成。共享同一份租约、iframe 和关闭前保存流程。
function useOpenRequest(launch: Launch | null, panels: Panels) {
  const { review, prompt } = useReview(launch)
  const requested = useRef<Launch | null>(null)
  const live = useRef<Launch | null>(null)
  const [settled, setSettled] = useState<Launch | null>(null)
  useLayoutEffect(() => {
    live.current = launch
    return () => {
      live.current = null
    }
  }, [launch])
  const start = useEffectEvent((item: Launch) => {
    if (live.current !== item || requested.current === item) return
    requested.current = item
    const current = () => live.current === item
    void panels
      .open(item.entry.app, {
        current,
        review,
        page: item.entry.mode === "page",
      })
      .finally(() => {
        if (current()) setSettled(item)
      })
  })
  useEffect(() => {
    if (!launch || panels.tabId !== launch.tabId || panels.busy) return
    const timer = window.setTimeout(() => start(launch), 0)
    return () => window.clearTimeout(timer)
  }, [launch, panels.tabId, panels.busy])
  return { settled: settled === launch, prompt }
}

function matchesLaunch(launch: Launch | null, app?: PluginPanelTab) {
  return (
    !!app &&
    !!launch &&
    !prefersPluginWindow(launch.entry.app) &&
    app.pluginSlug === launch.entry.app.pluginSlug &&
    app.appKey === launch.entry.app.appKey
  )
}

export function useWorkbenchPanel(panels: Panels, app?: PluginPanelTab) {
  const apps = useOptionalApps()
  const launch = apps?.launch ?? null
  const { isOpen, setOpen } = useAuxPanelContext()
  const { settled, prompt } = useOpenRequest(launch, panels)
  const shown = isOpen && matchesLaunch(launch, app)
  const leave = useEffectEvent(() => {
    if (launch && prefersPluginWindow(launch.entry.app)) {
      apps?.cancel()
      return
    }
    if (!app) setOpen(false)
    if (launch?.automatic && !app) apps?.select("work")
    else apps?.cancel()
  })
  useEffect(() => {
    if (!launch || !settled || shown || panels.busy) return
    leave()
  }, [launch, settled, shown, panels.busy])
  const showAssistant = apps?.setAssistant
  useEffect(() => {
    if (!shown || !launch || !app || launch.entry.mode === "page") return
    return onPluginAssistantMessage(app.id, () => showAssistant?.(true))
  }, [app, shown, launch, showAssistant])
  return {
    full: apps?.full ?? false,
    waiting: apps?.full && !shown && !settled,
    prompt,
  }
}

export function AppActions() {
  const { assistant, setAssistant, cancel, select, launch, preferences } =
    useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  const groups = useBotGroups()
  const linked =
    launch &&
    groups.groups.find(
      (group) => preferences.groupEntries[group.id] === launch.entry.id
    )
  return (
    <div className="flex h-10 shrink-0 items-center gap-1 border-b px-2">
      {groups.enabled && (
        <Button
          size="sm"
          variant="ghost"
          title={t("startGroup")}
          onClick={() => (linked ? groups.open(linked) : select("groups"))}
        >
          <MessagesSquare />
          <span className="max-lg:sr-only">{t("startGroup")}</span>
        </Button>
      )}
      {launch?.entry.mode !== "page" && (
        <Button
          size="sm"
          variant={assistant ? "secondary" : "ghost"}
          aria-pressed={assistant}
          className="aria-pressed:bg-primary/10 aria-pressed:text-primary"
          onClick={() => setAssistant(!assistant)}
        >
          <MessageSquareText />
          {t("assistant")}
        </Button>
      )}
      <Button
        variant="ghost"
        size="icon-sm"
        title={t("toPanel")}
        aria-label={t("toPanel")}
        onClick={cancel}
      >
        <PanelRightOpen />
      </Button>
    </div>
  )
}

export function AssistantHeading() {
  const { launch, setAssistant } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  return (
    <div className="flex h-10 shrink-0 items-center justify-between gap-2 border-b px-3 text-[13px] font-medium">
      <span className="truncate">
        {launch?.entry.label} ·{" "}
        {t(launch?.entry.project ? "assistant" : "single")}
      </span>
      <Button
        size="icon-xs"
        variant="ghost"
        aria-label={t("assistant")}
        onClick={() => setAssistant(false)}
      >
        <X />
      </Button>
    </div>
  )
}
