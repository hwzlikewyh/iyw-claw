"use client"

import {
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
} from "react"
import { ChevronsUpDown, Loader2 } from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog"
import {
  useAcpActions,
  useConnectionStore,
} from "@/contexts/acp-connections-context"
import { toErrorMessage } from "@/lib/app-error"
import { getTransport } from "@/lib/transport"
import { useTabStore } from "@/stores/tab-store"
import type { AppEntry } from "./entries"
import { useWorkbenchApps } from "./provider"
import { boundProjectTab, ownsPanel, useAppProjects } from "./open-projects"
import { readPreferences } from "./preferences"
import {
  inspectTasks,
  needsConfirmation,
  stopConfirmedTasks,
  type ExitTasks,
} from "./exit-tasks"

type Props = { app: AppEntry; entry: AppEntry }

function linkedId(links: Record<string, string>, id: string) {
  const match = Object.keys(links).find((key) => links[key] === id)
  return match ? Number(match) : undefined
}

function useExitState(entry: AppEntry, tabId?: string) {
  const { scope, inputs, preferences } = useWorkbenchApps()
  const groupId = linkedId(preferences.groupEntries, entry.id)
  const live = useRef(false)
  const store = useConnectionStore()
  const { cancel } = useAcpActions()
  const host = getTransport()
  useLayoutEffect(() => {
    live.current = true
    return () => {
      live.current = false
    }
  }, [])
  if (!tabId) return null
  const current = () => {
    if (!live.current || host !== getTransport()) return false
    const { bindings, groupEntries } = readPreferences(scope)
    const tab = boundProjectTab(
      entry,
      bindings[entry.id],
      useTabStore.getState().rawTabs
    )
    return tab?.id === tabId && groupId === linkedId(groupEntries, entry.id)
  }
  const queued = () => !!inputs.get(tabId)?.queued
  return { tabId, store, groupId, current, queued, cancel }
}

function useExitTarget({ app, entry }: Props) {
  const apps = useWorkbenchApps()
  const { panels, inputs, launch, dialog, setDialog } = apps
  const { projects, opened } = useAppProjects(app, apps)
  const tabId = opened.get(entry.id)?.id
  const state = useExitState(entry, tabId)
  const close = () => setDialog((value) => (value === dialog ? null : value))
  const choose = () => apps.setDialog({ kind: "choose", id: app.id })
  function cancelOpening() {
    // 尚未挂载的项目没有可关闭的面板。取消当前请求，保留标签上的草稿与任务。
    if (
      launch?.entry.id !== entry.id ||
      useTabStore.getState().activeTabId !== launch.tabId
    )
      return close()
    apps.select("work")
    choose()
  }
  function afterClose(keepTab: boolean) {
    const tabs = useTabStore.getState()
    const next = projects.find((item) => {
      const id = opened.get(item.id)?.id
      return (
        item.id !== entry.id && id && tabs.rawTabs.some((tab) => tab.id === id)
      )
    })
    close()
    if (launch?.entry.id === entry.id && tabs.activeTabId === tabId) {
      if (next) void apps.openEntry(next)
      else {
        apps.select("work")
        choose()
      }
    }
    if (tabId && !keepTab) tabs.closeTab(tabId)
  }
  return {
    state,
    panels,
    inputs,
    afterClose,
    cancelOpening,
    choose,
    close,
  }
}

type Target = ReturnType<typeof useExitTarget>
async function closeFrame(entry: AppEntry, target: Target) {
  const { panels, state, inputs } = target
  const host = panels.current()
  if (!state?.current() || !host) return false
  const tab = useTabStore
    .getState()
    .rawTabs.find((item) => item.id === state.tabId)
  if (!tab) return false
  const frames = host.tabs.filter((item) => ownsPanel(tab, item))
  const frame = frames.find(
    (item) =>
      item.pluginSlug === entry.app.pluginSlug &&
      item.appKey === entry.app.appKey
  )
  if (!frame || host.detachingId === frame.id || !(await host.close(frame.id)))
    return false
  if (!state.current()) return false
  const other = panels
    .current()
    ?.tabs.some((item) => item.id !== frame.id && ownsPanel(tab, item))
  const keep = !!other || !!inputs.get(tab.id)?.ephemeral || state.queued()
  target.afterClose(keep)
  return true
}

function useExit(props: Props) {
  const target = useExitTarget(props)
  const t = useTranslations("WorkbenchApps")
  const [tasks, setTasks] = useState<ExitTasks>()
  const [busy, setBusy] = useState(true)
  const inFlight = useRef(false)
  const execute = async (confirmed?: ExitTasks) => {
    if (inFlight.current) return
    inFlight.current = true
    setBusy(true)
    const { state } = target
    try {
      if (!state) return target.cancelOpening()
      if (!state.current()) return target.close()
      if (confirmed) await stopConfirmedTasks(state, confirmed)
      if (!state.current()) return target.close()
      const pending = await inspectTasks(state)
      if (!state.current()) return target.close()
      if (needsConfirmation(pending)) {
        setTasks(pending)
        if (confirmed) toast.error(t("notStopped"))
        return
      }
      if (await closeFrame(props.entry, target))
        toast.success(t("exited", { name: props.entry.label }))
      else {
        if (state.current()) toast.error(t("saveFailed"))
        target.close()
      }
    } catch (cause) {
      if (state?.current()) {
        console.warn("[workbench] project exit failed", {
          plugin: props.entry.app.pluginSlug,
          stage: confirmed ? "stop" : "inspect",
          cause: cause instanceof Error ? cause.name : typeof cause,
        })
        toast.error(toErrorMessage(cause))
      }
      target.close()
    } finally {
      setBusy(false)
      inFlight.current = false
    }
  }
  const check = useEffectEvent(() => void execute())
  useEffect(() => {
    check()
  }, [])
  return { ...target, busy, tasks, execute }
}
const CHECK_DELAY_MS = 220

function useCheckDelay() {
  const [elapsed, setElapsed] = useState(false)
  useEffect(() => {
    const timer = window.setTimeout(() => setElapsed(true), CHECK_DELAY_MS)
    return () => window.clearTimeout(timer)
  }, [])
  return elapsed
}

function ExitOptions({ flow }: { flow: ReturnType<typeof useExit> }) {
  const t = useTranslations("WorkbenchApps")
  const { busy, tasks, choose, close, execute } = flow
  if (!tasks) return null
  return (
    <>
      <Button
        disabled={busy}
        variant="secondary"
        className="h-12 justify-start rounded-lg px-3 text-[13px]"
        onClick={choose}
      >
        <ChevronsUpDown className="text-primary" />
        {t("switchKeep")}
      </Button>
      <div className="flex justify-end gap-2 [&>button]:rounded-lg">
        <Button variant="outline" disabled={busy} onClick={close}>
          {t("cancel")}
        </Button>
        {!tasks.blocked && (
          <Button
            variant="ghost"
            disabled={busy}
            className="text-destructive hover:bg-destructive/10 hover:text-destructive"
            onClick={() => void execute(tasks)}
          >
            {busy && <Loader2 className="animate-spin" />}
            {t("stopExit")}
          </Button>
        )}
      </div>
    </>
  )
}

export function ExitProject(props: Props) {
  const t = useTranslations("WorkbenchApps")
  const flow = useExit(props)
  const elapsed = useCheckDelay()
  const { busy, tasks, close } = flow
  if (!tasks && !elapsed) return null
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) close()
      }}
    >
      <DialogContent
        showCloseButton={!busy}
        className="gap-5 rounded-[20px] sm:max-w-[470px]"
      >
        <DialogTitle className="text-base">{t("exitTitle")}</DialogTitle>
        <DialogDescription className="text-[13px] leading-relaxed">
          {tasks
            ? t(
                tasks.blocked
                  ? "protectedInput"
                  : tasks.runs.length
                    ? "busyGroupExit"
                    : "busyExit",
                { name: props.entry.label }
              )
            : t("checking")}
        </DialogDescription>
        <ExitOptions flow={flow} />
      </DialogContent>
    </Dialog>
  )
}
