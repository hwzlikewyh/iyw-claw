"use client"

import {
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
} from "react"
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
import { useOptionalApps } from "./provider"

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
  const source = apps?.panels
  useLayoutEffect(() => {
    source?.publish(panels)
  }, [source, panels])
  useLayoutEffect(() => () => source?.publish(null), [source])
  const { isOpen, setOpen } = useAuxPanelContext()
  const { settled, prompt } = useOpenRequest(launch, panels)
  const shown = isOpen && matchesLaunch(launch, app)
  const leave = useEffectEvent(() => {
    if (launch && prefersPluginWindow(launch.entry.app)) {
      apps?.cancel()
      return
    }
    if (!app && launch && (launch.automatic || launch.entry.mode !== "page")) {
      apps?.select("work")
      return
    }
    if (!app) setOpen(false)
    apps?.cancel()
  })
  useEffect(() => {
    if (!launch || !settled || shown || panels.busy) return
    leave()
  }, [launch, settled, shown, panels.busy])
  const setDock = apps?.setDock
  useEffect(() => {
    if (!shown || !launch || !app || launch.entry.mode === "page") return
    return onPluginAssistantMessage(app.id, () =>
      setDock?.((current) =>
        current?.kind === "assistant"
          ? current
          : { kind: "assistant", wide: false }
      )
    )
  }, [app, shown, launch, setDock])
  return {
    full: apps?.full ?? false,
    waiting: apps?.full && !shown && !settled,
    prompt,
  }
}
