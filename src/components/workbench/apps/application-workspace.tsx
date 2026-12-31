"use client"

import { useEffect, useMemo, useRef, useState, type ReactNode } from "react"
import { ChevronDown, Copy, Loader2, PanelRightOpen } from "lucide-react"
import { useAuxPanelContext } from "@/contexts/aux-panel-context"
import { useTranslations } from "next-intl"
import { TabBar } from "@/components/tabs/tab-bar"
import { Button } from "@/components/ui/button"
import { useIsMobile } from "@/hooks/use-mobile"
import { cn } from "@/lib/utils"
import { AppActions } from "./app-actions"
import { ExpandList } from "./rail-footer"
import { ProjectChat } from "./project-chat"
import { useWorkbenchApps } from "./provider"
import { GroupDrafts } from "./group-drafts"

const FLOATING_UI =
  '[role="dialog"]:not(dialog), [role="menu"], [role="listbox"], [data-radix-popper-content-wrapper], [data-dock-trigger]'

function focusTrigger(kind: string) {
  document
    .querySelector<HTMLElement>('[data-dock-trigger="' + kind + '"]')
    ?.focus()
}

function escapeDock(event: KeyboardEvent) {
  if (event.key !== "Escape" || event.defaultPrevented || event.isComposing)
    return false
  return !document.querySelector(
    '[data-radix-popper-content-wrapper], [role="dialog"][data-state="open"]'
  )
}

function useDismissDock() {
  const { dock, setDock } = useWorkbenchApps()
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!dock || dock.wide) return
    const outside = (event: PointerEvent) => {
      const node = event.target
      if (
        !(node instanceof Element) ||
        ref.current?.contains(node) ||
        node.closest(FLOATING_UI)
      )
        return
      setDock(null)
    }
    const escape = (event: KeyboardEvent) => {
      if (!escapeDock(event)) return
      setDock(null)
      focusTrigger(dock.kind)
    }
    const checkFrame = () => {
      if (
        document.activeElement instanceof HTMLIFrameElement &&
        !ref.current?.contains(document.activeElement)
      )
        setDock(null)
    }
    let frame: number | undefined
    const blur = () => {
      if (frame !== undefined) cancelAnimationFrame(frame)
      frame = requestAnimationFrame(checkFrame)
    }
    document.addEventListener("pointerdown", outside, true)
    window.addEventListener("keydown", escape)
    window.addEventListener("blur", blur)
    return () => {
      if (frame !== undefined) cancelAnimationFrame(frame)
      document.removeEventListener("pointerdown", outside, true)
      window.removeEventListener("keydown", escape)
      window.removeEventListener("blur", blur)
    }
  }, [dock, setDock])
  return ref
}

type DockTools = { setTools: (element: HTMLDivElement | null) => void }

function DockHeading({ setTools }: DockTools) {
  const t = useTranslations("WorkbenchApps")
  const { launch, dock, setDock } = useWorkbenchApps()
  if (!launch || !dock) return null
  const name = launch.entry.label + " · " + t(dock.kind)
  return (
    <div className="flex min-h-12 shrink-0 items-center gap-1.5 border-b pr-3 pl-4 max-sm:px-2 [&>button]:rounded-lg">
      <h2 className="mr-auto truncate text-sm font-semibold" title={name}>
        {name}
      </h2>
      {dock.wide && dock.kind === "assistant" && <div ref={setTools} />}
      {dock.wide ? (
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={t("floatChat")}
          title={t("floatChat")}
          onClick={() => setDock({ ...dock, wide: false })}
        >
          <Copy />
        </Button>
      ) : (
        <Button
          size="sm"
          variant="ghost"
          className="bg-primary/5 text-xs text-primary hover:bg-primary/10 hover:text-primary"
          title={t("viewProcess")}
          onClick={() => setDock({ ...dock, wide: true })}
        >
          <PanelRightOpen />
          {t("expand")}
        </Button>
      )}
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={t("foldChat")}
        title={t("foldChat")}
        onClick={() => {
          setDock(null)
          focusTrigger(dock.kind)
        }}
      >
        <ChevronDown />
      </Button>
    </div>
  )
}

function useChatPresentation() {
  const { launch, full, dock, setDock } = useWorkbenchApps()
  const [assistantTools, setTools] = useState<HTMLDivElement | null>(null)
  const tabId = full ? launch?.tabId : null
  return useMemo(() => {
    const sent = () =>
      setDock((prev) => (prev === dock && !prev?.wide ? null : prev))
    const expand = () =>
      setDock((prev) =>
        prev === dock && prev ? { ...prev, wide: true } : prev
      )
    const chat = tabId
      ? {
          tabId,
          quick: !dock?.wide,
          visible: dock?.kind === "assistant",
          sent,
          expand,
          assistantTools,
        }
      : null
    return { chat, setTools, sent, expand }
  }, [tabId, dock, setDock, assistantTools])
}

function WorkspaceHeader({ showTabs }: { showTabs: boolean }) {
  const { full } = useWorkbenchApps()
  const mobile = useIsMobile()
  if (full) return <AppActions />
  return (
    <div className="flex min-w-0 shrink-0 items-center">
      {!mobile && <ExpandList />}
      {showTabs && (
        <div className="min-w-0 flex-1">
          <TabBar />
        </div>
      )}
    </div>
  )
}

function useDockStyle() {
  const { full, dock } = useWorkbenchApps()
  return cn(
    "relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden",
    full && "pointer-events-auto flex-none bg-background",
    full &&
      dock?.wide &&
      "w-[clamp(364px,28vw,434px)] border-l max-[820px]:absolute max-[820px]:inset-y-0 max-[820px]:right-0 max-[610px]:w-full",
    full &&
      !dock?.wide &&
      "absolute top-1.5 right-2.5 h-[min(480px,calc(100%-18px))] w-[min(376px,calc(100%-20px))] rounded-2xl border shadow-[0_10px_34px_#101b3430] max-[610px]:right-1.5 max-[610px]:h-[min(530px,calc(100%-14px))] max-[610px]:w-[calc(100%-12px)]",
    full && !dock && "hidden"
  )
}

function EditorSlot() {
  const { isOpen } = useAuxPanelContext()
  const { full, launch, setSlot } = useWorkbenchApps()
  const t = useTranslations("PluginPanels")
  return (
    <div ref={setSlot} hidden={!full} className="min-w-0 flex-1">
      {full && !isOpen && launch && (
        <div
          role="status"
          className="flex h-full flex-col items-center justify-center gap-3 bg-background text-sm text-muted-foreground"
        >
          <Loader2 className="size-5 motion-safe:animate-spin" aria-hidden />
          {t("pluginOpening", { name: launch.entry.label })}
        </div>
      )}
    </div>
  )
}

// 会话和插件槽位始终在原位置。折叠、浮层及展开共用同一份输入、消息流和权限卡片。
export function ApplicationWorkspace({
  children,
  showTabs,
}: {
  children: ReactNode
  showTabs: boolean
}) {
  const { full, scope, dock } = useWorkbenchApps()
  const t = useTranslations("WorkbenchApps")
  const dockStyle = useDockStyle()
  const { chat, setTools, sent, expand } = useChatPresentation()
  const ref = useDismissDock()
  const group = full && dock?.kind === "group"
  return (
    <>
      <WorkspaceHeader showTabs={showTabs} />
      <div className="relative flex min-h-0 flex-1 overflow-hidden">
        <EditorSlot />
        <div
          ref={ref}
          id="workbench-dock"
          role={full ? "region" : undefined}
          aria-label={full && dock ? t(dock.kind) : undefined}
          className={dockStyle}
          inert={(full && !dock) || undefined}
        >
          {full && <DockHeading setTools={setTools} />}
          <div
            className={cn(
              "relative min-h-0 flex-1 overflow-hidden",
              group && "hidden"
            )}
            inert={group || undefined}
          >
            <ProjectChat.Provider value={chat}>{children}</ProjectChat.Provider>
          </div>
          <GroupDrafts key={scope} sent={sent} expand={expand} />
        </div>
      </div>
    </>
  )
}
