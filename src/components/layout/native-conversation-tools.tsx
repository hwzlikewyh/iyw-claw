"use client"

import { useEffect, useEffectEvent, useLayoutEffect, useState } from "react"
import { useTranslations } from "next-intl"
import { ArrowLeft, PackageOpen, X } from "lucide-react"
import { Button } from "@/components/ui/button"
import { TaskArtifactsTab } from "./aux-panel-artifacts-tab"
import { AuxPanel } from "./aux-panel"
import { TerminalPanel } from "@/components/terminal/terminal-panel"
import { FileWorkspacePanel } from "@/components/files/file-workspace-panel"
import { WorkbenchRoutePage } from "@/components/workbench/workbench-content"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import { useAuxPanelContext } from "@/contexts/aux-panel-context"
import { useTerminalContext } from "@/contexts/terminal-context"
import {
  useWorkspaceActions,
  useWorkspaceFileTabs,
  useWorkspaceView,
} from "@/contexts/workspace-context"
import { useTabStore } from "@/contexts/tab-context"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import { usePluginComposerContext } from "@/lib/plugin-composer-context"
import { observeNativeDraft } from "@/lib/native-plugin-draft"
import { registerNativePluginModel } from "@/lib/native-plugin-model"
import { useNativeFileShortcuts } from "@/hooks/use-native-file-shortcuts"
import { toast } from "sonner"
import { getFolder } from "@/lib/api"
import { isAgentType } from "@/lib/types"
import {
  ATTACH_FILE_TO_SESSION_EVENT,
  type AttachFileToSessionDetail,
} from "@/lib/session-attachment-events"

type Section = "artifacts" | "auxiliary"
interface Props {
  section: Section
  folder: number
  conversation: number
  agent: string
  view: string
}

function notifyHost(
  view: string,
  action: "close" | "attach" | "openBrowser",
  path?: string
) {
  const host = window as Window & {
    ipc?: { postMessage: (message: string) => void }
  }
  host.ipc?.postMessage(JSON.stringify({ view, action, path }))
}

function useToolScope(
  { folder, conversation, agent, view: propsView }: Props,
  attempt: number
) {
  const hydrated = useTabStore((s) => s.tabsHydrated)
  const [scope, setScope] = useState<{ root: string; tab: string } | null>(null)
  const [error, setError] = useState("")
  useEffect(() => {
    if (!hydrated) return
    let live = true
    async function open() {
      setError("")
      const detail = folder > 0 ? await getFolder(folder) : null
      if (!live) return
      if (detail) useAppWorkspaceStore.getState().upsertFolder(detail)
      const tabs = useTabStore.getState()
      if (detail && conversation > 0 && isAgentType(agent)) {
        tabs.openTab(detail.id, conversation, agent)
      } else if (conversation > 0) {
        throw new Error("会话信息不完整")
      } else if (detail) {
        await tabs.openNewConversationTab(detail.id, detail.path, {
          folderDefaultAgent: isAgentType(agent) ? agent : null,
        })
      } else {
        tabs.openChatModeTab(
          isAgentType(agent) && propsView
            ? { independentDraft: { id: propsView, agentType: agent } }
            : undefined
        )
      }
      const tab = useTabStore.getState().activeTabId
      if (live && tab) setScope({ root: detail?.path ?? "", tab })
    }
    void open().catch((reason) => {
      if (live)
        setError(reason instanceof Error ? reason.message : String(reason))
    })
    return () => {
      live = false
    }
  }, [folder, conversation, agent, propsView, attempt, hydrated])
  return { scope, error }
}

export function NativeConversationTools(props: Props) {
  useNativeFileShortcuts(props.view)
  const common = useTranslations("Folder.common")
  const artifacts = useTranslations("Folder.taskArtifacts")
  const [attempt, setAttempt] = useState(0)
  const { scope, error } = useToolScope(props, attempt)
  const conversation = useTabStore(
    (s) =>
      s.tabs.find((tab) => tab.id === scope?.tab)?.conversationId ??
      props.conversation
  )
  useLayoutEffect(() => {
    if (scope && props.section === "auxiliary" && !props.conversation)
      return observeNativeDraft(scope.tab, props.view, (error) =>
        toast.error(String(error))
      )
  }, [scope, props.section, props.conversation, props.view])
  useLayoutEffect(() => {
    if (scope && props.section === "auxiliary" && props.view)
      return registerNativePluginModel({
        view: props.view,
        tab: scope.tab,
        conversation,
      })
  }, [scope, props.section, props.view, conversation])
  const close = () => notifyHost(props.view, "close")
  useEffect(() => {
    if (!scope) return
    const stop = usePluginComposerContext.subscribe((state, previous) => {
      const plugins = state.entries[scope.tab]?.plugins
      const prior = previous.entries[scope.tab]?.plugins
      if (plugins === prior) return
      const host = window as Window & {
        ipc?: { postMessage: (message: string) => void }
      }
      for (const plugin of plugins ?? []) {
        if (!prior?.includes(plugin))
          host.ipc?.postMessage(
            JSON.stringify({ view: props.view, action: "addPlugin", plugin })
          )
      }
    })
    const failed = (event: Event) => {
      const error = (event as CustomEvent<{ message: string }>).detail
      if (error?.message) toast.error(error.message)
    }
    window.addEventListener("gpui-plugin-insert-error", failed)
    return () => {
      stop()
      window.removeEventListener("gpui-plugin-insert-error", failed)
    }
  }, [scope, props.view])
  useEffect(() => {
    const attach = (e: Event) => {
      const { tabId, path } = (e as CustomEvent<AttachFileToSessionDetail>)
        .detail
      if (scope && tabId === scope.tab && path)
        notifyHost(props.view, "attach", path)
    }
    const key = (e: KeyboardEvent) => {
      if (
        e.defaultPrevented ||
        document.querySelector(
          '[role="dialog"][data-state="open"],dialog:modal,[role="menu"]'
        )
      )
        return
      if (
        (props.section !== "auxiliary" && e.key === "Escape") ||
        (props.section === "auxiliary" &&
          (e.ctrlKey || e.metaKey) &&
          e.key.toLowerCase() === "e")
      ) {
        e.preventDefault()
        notifyHost(props.view, "close")
      }
    }
    window.addEventListener(ATTACH_FILE_TO_SESSION_EVENT, attach)
    window.addEventListener("keydown", key)
    return () => {
      window.removeEventListener(ATTACH_FILE_TO_SESSION_EVENT, attach)
      window.removeEventListener("keydown", key)
    }
  }, [props.view, props.section, scope])
  const { activeFileTab } = useWorkspaceFileTabs()
  const { activePane } = useWorkspaceView()
  const { activateConversationPane } = useWorkspaceActions()
  const editor = activeFileTab && activePane === "files"
  return (
    <div className="relative flex h-dvh min-h-0 flex-col overflow-hidden bg-background">
      {!scope ? (
        <div className="m-auto text-sm" role="status">
          {error || common("loading")}
          {error && (
            <Button variant="ghost" onClick={() => setAttempt((v) => v + 1)}>
              {artifacts("retry")}
            </Button>
          )}
        </div>
      ) : props.section === "auxiliary" ? (
        <AuxiliaryBody
          close={close}
          openBrowser={() => notifyHost(props.view, "openBrowser")}
        />
      ) : editor ? (
        <>
          <Back onClick={activateConversationPane} />
          <FileWorkspacePanel isVisible />
        </>
      ) : (
        <>
          <header className="flex h-11 shrink-0 items-center gap-2 border-b bg-muted/15 px-3 pr-12 text-sm font-medium">
            <PackageOpen className="size-4 text-muted-foreground" />
            {artifacts("title")}
          </header>
          <TaskArtifactsTab
            conversationId={props.conversation || null}
            displayMode="browser"
          />
        </>
      )}
      {(!scope || props.section !== "auxiliary") && (
        <Button
          variant="ghost"
          size="icon-sm"
          className="absolute top-2 right-2 z-20 bg-background/70"
          onClick={close}
          aria-label={common("close")}
        >
          <X />
        </Button>
      )}
    </div>
  )
}

function Back({ onClick }: { onClick: () => void }) {
  const t = useTranslations("Browser")
  return (
    <Button
      variant="ghost"
      size="sm"
      className="w-fit shrink-0"
      onClick={onClick}
    >
      <ArrowLeft />
      {t("back")}
    </Button>
  )
}

function AuxiliaryBody({
  close,
  openBrowser,
}: {
  close: () => void
  openBrowser: () => void
}) {
  const { restored, isOpen, setOpen, openTab } = useAuxPanelContext()
  const terminal = useTerminalContext()
  const route = useWorkbenchRoute()
  const { activeFileTab } = useWorkspaceFileTabs()
  const { activePane } = useWorkspaceView()
  const { activateConversationPane } = useWorkspaceActions()
  const receiveTerminal = useEffectEvent(() => {
    const host = window as Window & {
      __IYW_PROJECT_TERMINAL__?: {
        view: string
        terminal: { path: string; title: string }
      }
    }
    const request = host.__IYW_PROJECT_TERMINAL__
    if (
      !request ||
      request.view !== new URLSearchParams(location.search).get("view")
    )
      return
    delete host.__IYW_PROJECT_TERMINAL__
    route.openConversations()
    activateConversationPane()
    void terminal.createTerminalInDirectory(
      request.terminal.path,
      request.terminal.title
    )
  })
  useEffect(() => {
    const receive = () => receiveTerminal()
    window.addEventListener("gpui-project-terminal", receive)
    receive()
    return () => window.removeEventListener("gpui-project-terminal", receive)
  }, [])
  useEffect(() => {
    // 原生宿主控制面板开关，草稿插件流程不能仅隐藏网页而留下空白容器。
    if (restored && !isOpen) setOpen(true)
  }, [restored, isOpen, setOpen])
  const editor = Boolean(activeFileTab && activePane === "files")
  const detail = editor || !route.isConversations || terminal.isOpen
  const back = () => {
    if (terminal.isOpen) terminal.toggle()
    activateConversationPane()
    route.openConversations()
    openTab("home")
  }
  return (
    <>
      <div className={detail ? "hidden" : "flex min-h-0 flex-1 flex-col"}>
        <AuxPanel onCollapse={close} onOpenBrowser={openBrowser} />
      </div>
      {detail && <Back onClick={back} />}
      {!route.isConversations ? (
        <div className="min-h-0 flex-1 overflow-auto">
          <WorkbenchRoutePage />
        </div>
      ) : terminal.isOpen ? (
        <div className="min-h-0 flex-1">
          <TerminalPanel />
        </div>
      ) : (
        editor && (
          <div className="min-h-0 flex-1">
            <FileWorkspacePanel isVisible />
          </div>
        )
      )}
    </>
  )
}
