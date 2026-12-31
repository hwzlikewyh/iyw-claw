"use client"

import {
  Suspense,
  useMemo,
  useCallback,
  useEffect,
  useRef,
  useState,
  type RefCallback,
} from "react"
import dynamic from "next/dynamic"
import type { ImperativePanelGroupHandle } from "react-resizable-panels"
import { FolderTitleBar } from "@/components/layout/folder-title-bar"
import { NetworkStatusBar } from "@/components/layout/network-status-bar"
import { useNewConversationBrowser } from "@/hooks/use-new-conversation-browser"
import { Sidebar } from "@/components/layout/sidebar"
import {
  AppWorkspaceProvider,
  ConversationStatusEventBridge,
} from "@/contexts/app-workspace-context"
import { useActiveFolder } from "@/contexts/active-folder-context"
import { TaskProvider } from "@/contexts/task-context"
import { AlertProvider } from "@/contexts/alert-context"
import {
  AcpConnectionsProvider,
  useAcpActions,
} from "@/contexts/acp-connections-context"
import { DelegationProvider } from "@/contexts/delegation-context"
import { ConversationRuntimeProvider } from "@/contexts/conversation-runtime-context"
import { TabProvider, useTabStore, useTabActions } from "@/contexts/tab-context"
import { SessionStatsProvider } from "@/contexts/session-stats-context"
import { SidebarProvider, useSidebarContext } from "@/contexts/sidebar-context"
import { SidebarViewOptionsProvider } from "@/contexts/sidebar-view-options-context"
import { SearchDialogProvider } from "@/contexts/search-dialog-context"
import { AutomationsViewProvider } from "@/contexts/automations-view-context"
import {
  WorkbenchRouteProvider,
  useWorkbenchRoute,
} from "@/contexts/workbench-route-context"
import { WorkbenchRoutePage } from "@/components/workbench/workbench-content"
import { BotGroupsProvider } from "@/contexts/bot-groups-context"
import { BotGroupsPage } from "@/components/bot-groups/bot-groups-page"
import {
  AuxPanelProvider,
  useAuxPanelContext,
} from "@/contexts/aux-panel-context"
import {
  TerminalProvider,
  useTerminalContext,
} from "@/contexts/terminal-context"
import { GitCredentialProvider } from "@/contexts/git-credential-context"
import {
  WorkspaceProvider,
  useWorkspaceActions,
  useWorkspaceFileTabs,
  useWorkspaceView,
} from "@/contexts/workspace-context"
import { BrowserProvider, useBrowser } from "@/contexts/browser-context"
import {
  InteractivePageProvider,
  useInteractivePage,
} from "@/contexts/interactive-page-context"
import { RemoteConnectionGate } from "@/contexts/remote-connection-context"
import { UpdateProvider } from "@/components/providers/update-provider"
import { TabBar } from "@/components/tabs/tab-bar"
import { TerminalPanel } from "@/components/terminal/terminal-panel"
import { PluginPresentationProvider } from "@/components/layout/plugin-presentation"
import { MobileAuxPanel } from "@/components/layout/mobile-aux-panel"
import { FileWorkspaceTabBar } from "@/components/files/file-workspace-tab-bar"
import { FileWorkspacePanel } from "@/components/files/file-workspace-panel"
import { ExternalConflictDialog } from "@/components/files/external-conflict-dialog"
import { WebSettingsDialog } from "@/components/settings/web-settings-dialog"
import { TrayActionBridge } from "@/components/layout/tray-action-bridge"
import { AppToaster } from "@/components/ui/app-toaster"
import {
  DeepLinkBootstrap,
  ConversationFocusBridge,
} from "@/components/workspace/deep-link-bootstrap"
import { NativeShareInbox } from "@/components/native-share/native-share-inbox"
import { ModelCatalogBootstrap } from "@/components/workspace/model-catalog-bootstrap"
import {
  ResizableHandle,
  ResizablePanel,
  ResizablePanelGroup,
} from "@/components/ui/resizable"
import { cn } from "@/lib/utils"
import { scalePanelPixels, unscalePanelPixels } from "@/lib/panel-sizing"
import { useZoomLevel } from "@/hooks/use-appearance"
import { useIsMobile } from "@/hooks/use-mobile"
import {
  useWorkbenchApps,
  WorkbenchAppsProvider,
} from "@/components/workbench/apps/provider"
import { WorkbenchRail } from "@/components/workbench/apps/rail"
import { AppActions, AssistantHeading } from "@/components/workbench/apps/stage"
import { usePanelSlideOnToggle } from "@/hooks/use-panel-slide-on-toggle"
import { Sheet, SheetContent, SheetTitle } from "@/components/ui/sheet"
import { IywAccountProvider } from "@/contexts/iyw-account-context"
import { StartupLoginGate } from "@/components/account/startup-login-gate"
import { StartupCodexGate } from "@/components/account/startup-codex-gate"
import { groupOfTab } from "@/stores/tab-store"
import { APP_NAME } from "@/lib/brand"
import type { LayoutNode } from "@/lib/tab-group-layout"

function WorkspaceDocumentTitle() {
  const { activeFolder } = useActiveFolder()

  useEffect(() => {
    document.title = activeFolder
      ? `${activeFolder.name} - ${APP_NAME}`
      : APP_NAME
  }, [activeFolder])

  return null
}

// 仅在打开交互页面或内置浏览器时才渲染，按需加载以减小工作区首屏脚本。
const InteractivePagePanel = dynamic(
  () =>
    import("@/components/chat/interactive-page-panel").then(
      (mod) => mod.InteractivePagePanel
    ),
  { ssr: false }
)
const BrowserShell = dynamic(
  () =>
    import("@/components/browser/workspace-browser-shell").then(
      (mod) => mod.WorkspaceBrowserShell
    ),
  { ssr: false }
)
const TOAST_DURATION_MS = 15000
const WORKSPACE_PANEL_GROUP_ID = "workspace-panel-group"
const WORKSPACE_CONVERSATION_PANEL_ID = "workspace-conversation-panel"
const WORKSPACE_FILES_PANEL_ID = "workspace-files-panel"
const FOLDER_SHELL_GROUP_ID = "folder-shell-group"
const FOLDER_SHELL_LEFT_PANEL_ID = "folder-shell-left-panel"
const FOLDER_SHELL_MAIN_PANEL_ID = "folder-shell-main-panel"
const FOLDER_SHELL_RIGHT_PANEL_ID = "folder-shell-right-panel"
const FOLDER_MAIN_GROUP_ID = "folder-main-group"
const FOLDER_MAIN_WORKSPACE_PANEL_ID = "folder-main-workspace-panel"
const FOLDER_MAIN_TERMINAL_PANEL_ID = "folder-main-terminal-panel"
const DEFAULT_FUSION_LAYOUT: [number, number] = [56, 44]
const COLLAPSED_SIDEBAR_WIDTH_PX = 52
const MIN_CENTER_WIDTH_PX = 420
const MIN_WORKSPACE_HEIGHT_PX = 220
const LAYOUT_EPSILON = 0.25
const PANEL_RESIZE_KEYS = new Set([
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
  "ArrowUp",
  "End",
  "Home",
])

interface VisibleAcpTabOptions {
  tabs: ReadonlyArray<{ id: string }>
  activeTabId: string | null
  groupLayout: LayoutNode
  groupOf: Record<string, string>
  groupSelection: Record<string, string>
  tileByGroup: Record<string, boolean>
  isMobile: boolean
}

function buildVisibleAcpTabKeys({
  tabs,
  activeTabId,
  groupLayout,
  groupOf,
  groupSelection,
  tileByGroup,
  isMobile,
}: VisibleAcpTabOptions): Set<string> {
  const visible = new Set<string>()
  const groupByTab = new Map<string, string>()
  const firstByGroup = new Map<string, string>()
  for (const tab of tabs) {
    const groupId = groupOfTab(groupOf, groupLayout, tab.id)
    groupByTab.set(tab.id, groupId)
    if (!firstByGroup.has(groupId)) firstByGroup.set(groupId, tab.id)
  }
  const activeGroup = activeTabId ? groupByTab.get(activeTabId) : undefined
  for (const tab of tabs) {
    const groupId = groupByTab.get(tab.id)!
    if (isMobile && groupId !== activeGroup) continue
    const configured = groupSelection[groupId]
    const selected =
      activeGroup === groupId
        ? activeTabId
        : configured && groupByTab.get(configured) === groupId
          ? configured
          : firstByGroup.get(groupId)
    if (tileByGroup[groupId] || selected === tab.id) visible.add(tab.id)
  }
  return visible
}

function TabKeysSync() {
  const tabs = useTabStore((s) => s.tabs)
  const activeTabId = useTabStore((s) => s.activeTabId)
  const groupLayout = useTabStore((s) => s.groupLayout)
  const groupOf = useTabStore((s) => s.groupOf)
  const groupSelection = useTabStore((s) => s.groupSelection)
  const tileByGroup = useTabStore((s) => s.tileByGroup)
  const isMobile = useIsMobile()
  const { registerVisibleTabKeys } = useAcpActions()
  const keys = useMemo(
    () =>
      buildVisibleAcpTabKeys({
        tabs,
        activeTabId,
        groupLayout,
        groupOf,
        groupSelection,
        tileByGroup,
        isMobile,
      }),
    [
      activeTabId,
      groupLayout,
      groupOf,
      groupSelection,
      isMobile,
      tabs,
      tileByGroup,
    ]
  )
  useEffect(() => {
    registerVisibleTabKeys(keys)
  }, [keys, registerVisibleTabKeys])
  return null
}

function isSameLayout(a: number[], b: number[]): boolean {
  if (a.length !== b.length) return false
  return a.every((value, index) => Math.abs(value - b[index]) <= LAYOUT_EPSILON)
}

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value))
}

function toPercent(pixels: number, totalPixels: number): number {
  if (totalPixels <= 0) return 0
  return (pixels / totalPixels) * 100
}

function resolvePanelSizeRange(
  minPixels: number,
  maxPixels: number,
  totalPixels: number
): { minSize: number; maxSize: number } {
  const safeTotal = totalPixels > 0 ? totalPixels : 1
  const minSize = clamp(toPercent(minPixels, safeTotal), 0, 100)
  const maxSize = clamp(toPercent(maxPixels, safeTotal), minSize, 100)
  return { minSize, maxSize }
}

function WorkspaceRoutePage() {
  const { routeId } = useWorkbenchRoute()
  return routeId === "bot-groups" ? <BotGroupsPage /> : <WorkbenchRoutePage />
}

function WorkspaceContent({
  children,
  railSlotRef,
}: {
  children: React.ReactNode
  railSlotRef: RefCallback<HTMLDivElement>
}) {
  const { mode, filesMaximized } = useWorkspaceView()
  const { isOpen: browserOpen } = useBrowser()
  const { isOpen: pageOpen } = useInteractivePage()
  const { setActivePane } = useWorkspaceActions()
  const panelGroupRef = useRef<ImperativePanelGroupHandle | null>(null)
  const fusionLayoutRef = useRef<[number, number]>(DEFAULT_FUSION_LAYOUT)
  const browserLayoutRef = useRef<[number, number]>([50, 50])
  const desiredLayoutRef = useRef<[number, number]>(DEFAULT_FUSION_LAYOUT)
  const appliedLayoutRef = useRef<[number, number] | null>(null)
  const { full, assistant, setSlot } = useWorkbenchApps()
  const fusionVisible = !full && (pageOpen || browserOpen || mode === "fusion")
  const filesOverlay = !full && !pageOpen && !browserOpen && filesMaximized
  const isConversationSplit = useTabStore(
    (state) => state.groupLayout.type === "split"
  )

  const markConversationActive = useCallback(() => {
    if (!fusionVisible || filesOverlay) return
    setActivePane("conversation")
  }, [filesOverlay, fusionVisible, setActivePane])

  const markFileActive = useCallback(() => {
    if (browserOpen || mode !== "fusion") return
    setActivePane("files")
  }, [browserOpen, mode, setActivePane])

  const applyLayout = useCallback((layout: [number, number]) => {
    desiredLayoutRef.current = layout
    if (
      appliedLayoutRef.current &&
      isSameLayout(appliedLayoutRef.current, layout)
    ) {
      return
    }

    const panelGroup = panelGroupRef.current
    if (!panelGroup) return

    try {
      panelGroup.setLayout(layout)
      appliedLayoutRef.current = layout
    } catch {
      /* retry via onLayout */
    }
  }, [])

  useEffect(() => {
    if (fusionVisible) {
      applyLayout(
        pageOpen || browserOpen
          ? browserLayoutRef.current
          : fusionLayoutRef.current
      )
    }
  }, [applyLayout, browserOpen, fusionVisible, pageOpen])

  const handleLayout = useCallback(
    (layout: number[]) => {
      if (layout.length !== 2) return

      const normalizedLayout: [number, number] = [layout[0], layout[1]]
      appliedLayoutRef.current = normalizedLayout

      const desired = desiredLayoutRef.current
      if (!fusionVisible && !isSameLayout(normalizedLayout, desired)) {
        applyLayout(desired)
        return
      }

      if (!fusionVisible) return

      const [conversationSize, fileSize] = normalizedLayout
      if (conversationSize <= 0 || fileSize <= 0) return
      const target =
        pageOpen || browserOpen ? browserLayoutRef : fusionLayoutRef
      target.current = [conversationSize, fileSize]
    },
    [applyLayout, browserOpen, fusionVisible, pageOpen]
  )

  const { isConversations } = useWorkbenchRoute()
  const railInConversation = isConversations && !filesOverlay
  const railSlot = (
    <div
      ref={railSlotRef}
      className="pointer-events-none absolute inset-0 z-40"
    />
  )
  const fileWorkspaceVisible =
    !full &&
    isConversations &&
    !pageOpen &&
    !browserOpen &&
    (mode !== "conversation" || filesOverlay)

  return (
    <div className="relative h-full min-h-0 overflow-hidden">
      {/* Kept mounted (and only hidden) when a workbench route takes over, so
          background conversations keep streaming. `inert` drops it from the tab
          order behind the opaque route overlay. */}
      <div className="h-full min-h-0" inert={!isConversations || undefined}>
        <ResizablePanelGroup
          id={WORKSPACE_PANEL_GROUP_ID}
          ref={panelGroupRef}
          direction="horizontal"
          onLayout={handleLayout}
        >
          <ResizablePanel
            id={WORKSPACE_CONVERSATION_PANEL_ID}
            order={1}
            defaultSize={56}
            minSize={fusionVisible ? 25 : 0}
          >
            <section
              className={cn(
                "relative flex h-full min-h-0 flex-col overflow-hidden",
                (full ||
                  (!pageOpen && !browserOpen && mode === "conversation")) &&
                  "absolute inset-0 z-30 bg-background"
              )}
              onPointerDownCapture={markConversationActive}
              onFocusCapture={markConversationActive}
              inert={filesOverlay || undefined}
            >
              <div className="flex min-w-0 shrink-0">
                <div className="min-w-0 flex-1">
                  {!isConversationSplit && <TabBar />}
                </div>
                {full && <AppActions />}
              </div>
              <div className="relative flex min-h-0 flex-1 overflow-hidden">
                <div ref={setSlot} hidden={!full} className="min-w-0 flex-1" />
                <div
                  className={cn(
                    "relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden",
                    full && "max-w-[min(42%,27rem)] border-l",
                    full && !assistant && "hidden"
                  )}
                  inert={(full && !assistant) || undefined}
                >
                  {full && assistant && <AssistantHeading />}
                  <div className="relative min-h-0 flex-1 overflow-hidden">
                    {children}
                  </div>
                </div>
              </div>
              {railInConversation && railSlot}
            </section>
          </ResizablePanel>
          <ResizableHandle
            withHandle
            disabled={!fusionVisible}
            className={
              fusionVisible ? "" : "pointer-events-none w-0 opacity-0 after:w-0"
            }
          />
          <ResizablePanel
            id={WORKSPACE_FILES_PANEL_ID}
            order={2}
            defaultSize={44}
            minSize={fusionVisible ? 20 : 0}
          >
            {/* When maximized, overlay the file section across the entire
                workspace area instead of resizing the conversation panel — that
                would fire ResizeObserver on the conversation's stick-to-bottom
                scroll container and reset its position.
                The `absolute inset-0` resolves to the outer `relative` wrapper
                (the static `h-full` wrapper here is skipped), not the Panel
                root. This depends on react-resizable-panels keeping the Panel
                root at `position: static`; if a future version sets
                `position: relative` there, this overlay (and the mirrored
                `mode === "conversation"` overlay above) would clip to the
                Panel's allocated slice and need to be lifted outside the panel
                group. */}
            <section
              className={cn(
                "flex h-full min-h-0 flex-col overflow-hidden",
                filesOverlay && "absolute inset-0 z-30 bg-background"
              )}
              onPointerDownCapture={markFileActive}
              onFocusCapture={markFileActive}
              inert={full || undefined}
              aria-hidden={
                full || (!pageOpen && !browserOpen && mode === "conversation")
              }
            >
              {pageOpen ? (
                <InteractivePagePanel />
              ) : browserOpen ? (
                <BrowserShell />
              ) : (
                <>
                  <FileWorkspaceTabBar />
                  <div className="flex-1 min-h-0 overflow-hidden">
                    <FileWorkspacePanel isVisible={fileWorkspaceVisible} />
                  </div>
                </>
              )}
            </section>
          </ResizablePanel>
        </ResizablePanelGroup>
      </div>
      {!isConversations ? (
        <div className="absolute inset-0 z-40 bg-background">
          <WorkspaceRoutePage />
        </div>
      ) : null}
      {!railInConversation && railSlot}
    </div>
  )
}

function MobileWorkspaceContent({ children }: { children: React.ReactNode }) {
  const { mode, activePane } = useWorkspaceView()
  const { isOpen: browserOpen } = useBrowser()
  const { isOpen: pageOpen } = useInteractivePage()
  const { isConversations } = useWorkbenchRoute()

  const showConversation =
    mode === "conversation" || activePane === "conversation"

  return (
    <div className="relative h-full min-h-0 overflow-hidden">
      <div className="h-full min-h-0" inert={!isConversations || undefined}>
        {pageOpen ? (
          <InteractivePagePanel />
        ) : browserOpen ? (
          <BrowserShell />
        ) : showConversation ? (
          <section className="flex h-full min-h-0 flex-col overflow-hidden">
            <TabBar />
            <div className="relative flex-1 min-h-0 overflow-hidden">
              {children}
            </div>
          </section>
        ) : (
          <section className="flex h-full min-h-0 flex-col overflow-hidden">
            <FileWorkspaceTabBar />
            <div className="flex-1 min-h-0 overflow-hidden">
              <FileWorkspacePanel isVisible={isConversations} />
            </div>
          </section>
        )}
      </div>
      {!isConversations ? (
        <div className="absolute inset-0 z-40 bg-background">
          <WorkspaceRoutePage />
        </div>
      ) : null}
    </div>
  )
}

function BrowserFileMutualExclusion() {
  const { activeFileTabId } = useWorkspaceFileTabs()
  const { isOpen, closeBrowser } = useBrowser()
  const previousRef = useRef(activeFileTabId)
  useEffect(() => {
    const changed = previousRef.current !== activeFileTabId
    previousRef.current = activeFileTabId
    if (isOpen && changed && activeFileTabId) void closeBrowser()
  }, [activeFileTabId, closeBrowser, isOpen])
  return null
}

function MobileFolderWorkspaceShell({
  children,
}: {
  children: React.ReactNode
}) {
  const {
    isOpen: sidebarOpen,
    restored: sidebarRestored,
    toggle: toggleSidebar,
  } = useSidebarContext()
  const { isOpen: terminalOpen, toggle: toggleTerminal } = useTerminalContext()

  return (
    <div className="flex flex-1 min-h-0 overflow-hidden">
      <Sheet open={sidebarRestored && sidebarOpen} onOpenChange={toggleSidebar}>
        <SheetContent
          side="left"
          showCloseButton={false}
          className="w-[85%] max-w-[360px] p-0"
        >
          <SheetTitle className="sr-only">Sidebar</SheetTitle>
          <div className="flex h-full min-h-0">
            <WorkbenchRail />
            <div className="min-w-0 flex-1">
              <Sidebar />
            </div>
          </div>
        </SheetContent>
      </Sheet>

      <main className="flex h-full min-h-0 w-full flex-col overflow-hidden">
        <MobileWorkspaceContent>{children}</MobileWorkspaceContent>
      </main>

      <Sheet open={terminalOpen} onOpenChange={toggleTerminal}>
        <SheetContent
          side="bottom"
          showCloseButton={false}
          className="!h-[70vh] p-0"
        >
          <SheetTitle className="sr-only">Terminal</SheetTitle>
          <div className="h-full min-h-0 overflow-hidden">
            <TerminalPanel />
          </div>
        </SheetContent>
      </Sheet>
    </div>
  )
}

function FolderWorkspaceShell({
  children,
  auxSlotRef,
  railSlotRef,
}: {
  children: React.ReactNode
  auxSlotRef: RefCallback<HTMLDivElement>
  railSlotRef: RefCallback<HTMLDivElement>
}) {
  const { zoomLevel } = useZoomLevel()
  const {
    isOpen: sidebarRequested,
    restored: sidebarRestored,
    width: sidebarWidth,
    minWidth: sidebarMinWidth,
    maxWidth: sidebarMaxWidth,
    setWidth: setSidebarWidth,
  } = useSidebarContext()
  const {
    isOpen: auxRequested,
    restored: auxRestored,
    width: auxWidth,
    minWidth: auxMinWidth,
    maxWidth: auxMaxWidth,
    setWidth: setAuxWidth,
  } = useAuxPanelContext()
  const {
    isOpen: terminalRequested,
    height: terminalHeight,
    minHeight: terminalMinHeight,
    maxHeight: terminalMaxHeight,
    setHeight: setTerminalHeight,
  } = useTerminalContext()

  const { full } = useWorkbenchApps()
  const sidebarOpen = !full && sidebarRequested
  const auxOpen = !full && auxRequested
  const terminalOpen = !full && terminalRequested
  usePanelSlideOnToggle(
    FOLDER_SHELL_GROUP_ID,
    `${sidebarOpen}:${auxOpen}`,
    sidebarRestored && auxRestored
  )
  usePanelSlideOnToggle(FOLDER_MAIN_GROUP_ID, terminalOpen, true)

  const shellGroupRef = useRef<ImperativePanelGroupHandle | null>(null)
  const mainGroupRef = useRef<ImperativePanelGroupHandle | null>(null)
  const shellContainerRef = useRef<HTMLDivElement | null>(null)
  const mainContainerRef = useRef<HTMLDivElement | null>(null)
  const sidebarResizeActiveRef = useRef(false)

  const [shellWidth, setShellWidth] = useState(0)
  const [mainHeight, setMainHeight] = useState(0)
  const collapsedSidebarWidth = scalePanelPixels(
    full ? 0 : COLLAPSED_SIDEBAR_WIDTH_PX,
    zoomLevel
  )
  const scaledSidebarWidth = scalePanelPixels(sidebarWidth, zoomLevel)
  const scaledSidebarMinWidth = scalePanelPixels(sidebarMinWidth, zoomLevel)
  const scaledSidebarMaxWidth = scalePanelPixels(sidebarMaxWidth, zoomLevel)

  const handleSidebarDragging = useCallback((isDragging: boolean) => {
    sidebarResizeActiveRef.current = isDragging
  }, [])

  const handleSidebarResizeKeyDownCapture = useCallback(
    (event: React.KeyboardEvent<keyof HTMLElementTagNameMap>) => {
      if (PANEL_RESIZE_KEYS.has(event.key)) {
        sidebarResizeActiveRef.current = true
      }
    },
    []
  )

  const handleSidebarResizeKeyDown = useCallback(() => {
    sidebarResizeActiveRef.current = false
  }, [])

  const shellDesiredLayoutRef = useRef<[number, number, number]>([0, 100, 0])
  const shellAppliedLayoutRef = useRef<[number, number, number] | null>(null)
  const mainDesiredLayoutRef = useRef<[number, number]>([100, 0])
  const mainAppliedLayoutRef = useRef<[number, number] | null>(null)

  useEffect(() => {
    const container = shellContainerRef.current
    if (!container) return

    const updateWidth = (next: number) => {
      setShellWidth((prev) => (Math.abs(prev - next) < 1 ? prev : next))
    }

    updateWidth(container.clientWidth)
    const observer = new ResizeObserver((entries) => {
      updateWidth(entries[0]?.contentRect.width ?? container.clientWidth)
    })

    observer.observe(container)
    return () => {
      observer.disconnect()
    }
  }, [])

  useEffect(() => {
    const container = mainContainerRef.current
    if (!container) return

    const updateHeight = (next: number) => {
      setMainHeight((prev) => (Math.abs(prev - next) < 1 ? prev : next))
    }

    updateHeight(container.clientHeight)
    const observer = new ResizeObserver((entries) => {
      updateHeight(entries[0]?.contentRect.height ?? container.clientHeight)
    })

    observer.observe(container)
    return () => {
      observer.disconnect()
    }
  }, [])

  const buildShellLayout = useCallback((): [number, number, number] => {
    const requestedLeft = sidebarOpen
      ? clamp(scaledSidebarWidth, scaledSidebarMinWidth, scaledSidebarMaxWidth)
      : collapsedSidebarWidth
    const requestedRight = auxOpen
      ? clamp(auxWidth, auxMinWidth, auxMaxWidth)
      : 0

    const totalWidth =
      shellWidth > 0 ? shellWidth : requestedLeft + requestedRight + 960

    let left = requestedLeft
    let right = requestedRight

    const maxSideTotal = Math.max(0, totalWidth - MIN_CENTER_WIDTH_PX)
    const sideTotal = left + right
    if (sideTotal > maxSideTotal && sideTotal > 0) {
      const scale = maxSideTotal / sideTotal
      left *= scale
      right *= scale
    }

    const center = Math.max(1, totalWidth - left - right)
    const total = left + center + right

    return [(left / total) * 100, (center / total) * 100, (right / total) * 100]
  }, [
    auxMaxWidth,
    auxMinWidth,
    auxOpen,
    auxWidth,
    collapsedSidebarWidth,
    scaledSidebarMaxWidth,
    scaledSidebarMinWidth,
    scaledSidebarWidth,
    shellWidth,
    sidebarOpen,
  ])

  const buildMainLayout = useCallback((): [number, number] => {
    if (!terminalOpen) {
      return [100, 0]
    }

    const requestedTerminalHeight = clamp(
      terminalHeight,
      terminalMinHeight,
      terminalMaxHeight
    )
    const totalHeight =
      mainHeight > 0 ? mainHeight : requestedTerminalHeight + 640

    const maxTerminalHeight = Math.max(0, totalHeight - MIN_WORKSPACE_HEIGHT_PX)
    const terminal = Math.min(requestedTerminalHeight, maxTerminalHeight)
    const workspace = Math.max(1, totalHeight - terminal)
    const total = workspace + terminal

    return [(workspace / total) * 100, (terminal / total) * 100]
  }, [
    mainHeight,
    terminalHeight,
    terminalMaxHeight,
    terminalMinHeight,
    terminalOpen,
  ])

  const applyShellLayout = useCallback((layout: [number, number, number]) => {
    shellDesiredLayoutRef.current = layout
    if (
      shellAppliedLayoutRef.current &&
      isSameLayout(shellAppliedLayoutRef.current, layout)
    ) {
      return
    }

    const shellGroup = shellGroupRef.current
    if (!shellGroup) return

    try {
      shellGroup.setLayout(layout)
      shellAppliedLayoutRef.current = layout
    } catch {
      /* retry via onLayout */
    }
  }, [])

  const applyMainLayout = useCallback((layout: [number, number]) => {
    mainDesiredLayoutRef.current = layout
    if (
      mainAppliedLayoutRef.current &&
      isSameLayout(mainAppliedLayoutRef.current, layout)
    ) {
      return
    }

    const mainGroup = mainGroupRef.current
    if (!mainGroup) return

    try {
      mainGroup.setLayout(layout)
      mainAppliedLayoutRef.current = layout
    } catch {
      /* retry via onLayout */
    }
  }, [])

  useEffect(() => {
    applyShellLayout(buildShellLayout())
  }, [applyShellLayout, buildShellLayout])

  useEffect(() => {
    applyMainLayout(buildMainLayout())
  }, [applyMainLayout, buildMainLayout])

  const handleShellLayout = useCallback(
    (layout: number[]) => {
      if (layout.length !== 3) return

      const normalizedLayout: [number, number, number] = [
        layout[0],
        layout[1],
        layout[2],
      ]
      shellAppliedLayoutRef.current = normalizedLayout

      const desired = shellDesiredLayoutRef.current
      const shouldEnforceDesiredLayout =
        !auxOpen && normalizedLayout[2] > LAYOUT_EPSILON

      if (
        shouldEnforceDesiredLayout &&
        !isSameLayout(normalizedLayout, desired)
      ) {
        applyShellLayout(desired)
        return
      }

      if (shellWidth <= 0) return

      if (sidebarOpen && sidebarResizeActiveRef.current) {
        const nextScaledSidebarWidth = (normalizedLayout[0] / 100) * shellWidth
        const withinSidebarRange =
          nextScaledSidebarWidth >= scaledSidebarMinWidth - 1 &&
          nextScaledSidebarWidth <= scaledSidebarMaxWidth + 1
        const nextSidebarWidth = unscalePanelPixels(
          nextScaledSidebarWidth,
          zoomLevel
        )
        if (
          withinSidebarRange &&
          Math.abs(nextSidebarWidth - sidebarWidth) >= 1
        ) {
          setSidebarWidth(nextSidebarWidth)
        }
      }

      if (auxOpen) {
        const nextAuxWidth = (normalizedLayout[2] / 100) * shellWidth
        const withinAuxRange =
          nextAuxWidth >= auxMinWidth - 1 && nextAuxWidth <= auxMaxWidth + 1
        if (withinAuxRange && Math.abs(nextAuxWidth - auxWidth) >= 1) {
          setAuxWidth(nextAuxWidth)
        }
      }
    },
    [
      applyShellLayout,
      auxMaxWidth,
      auxMinWidth,
      auxOpen,
      auxWidth,
      setAuxWidth,
      setSidebarWidth,
      shellWidth,
      scaledSidebarMaxWidth,
      scaledSidebarMinWidth,
      sidebarOpen,
      sidebarWidth,
      zoomLevel,
    ]
  )

  const handleMainLayout = useCallback(
    (layout: number[]) => {
      if (layout.length !== 2) return

      const normalizedLayout: [number, number] = [layout[0], layout[1]]
      mainAppliedLayoutRef.current = normalizedLayout

      const desired = mainDesiredLayoutRef.current
      if (
        !terminalOpen &&
        normalizedLayout[1] > LAYOUT_EPSILON &&
        !isSameLayout(normalizedLayout, desired)
      ) {
        applyMainLayout(desired)
        return
      }

      if (!terminalOpen || mainHeight <= 0) return

      const nextTerminalHeight = (normalizedLayout[1] / 100) * mainHeight
      const withinTerminalRange =
        nextTerminalHeight >= terminalMinHeight - 1 &&
        nextTerminalHeight <= terminalMaxHeight + 1
      if (
        withinTerminalRange &&
        Math.abs(nextTerminalHeight - terminalHeight) >= 1
      ) {
        setTerminalHeight(nextTerminalHeight)
      }
    },
    [
      applyMainLayout,
      mainHeight,
      setTerminalHeight,
      terminalHeight,
      terminalMaxHeight,
      terminalMinHeight,
      terminalOpen,
    ]
  )

  const safeShellWidth = shellWidth > 0 ? shellWidth : 1440
  const sidebarSizeRange = resolvePanelSizeRange(
    scaledSidebarMinWidth,
    scaledSidebarMaxWidth,
    safeShellWidth
  )
  const collapsedSidebarSizeRange = resolvePanelSizeRange(
    collapsedSidebarWidth,
    collapsedSidebarWidth,
    safeShellWidth
  )
  const auxSizeRange = resolvePanelSizeRange(
    auxMinWidth,
    auxMaxWidth,
    safeShellWidth
  )

  const safeMainHeight = mainHeight > 0 ? mainHeight : 900
  const terminalSizeRange = resolvePanelSizeRange(
    terminalMinHeight,
    terminalMaxHeight,
    safeMainHeight
  )
  const sidebarDefaultSize = sidebarOpen
    ? clamp(18, sidebarSizeRange.minSize, sidebarSizeRange.maxSize)
    : collapsedSidebarSizeRange.maxSize
  const auxDefaultSize = auxOpen
    ? clamp(18, auxSizeRange.minSize, auxSizeRange.maxSize)
    : 0
  const mainDefaultSize = clamp(
    100 - sidebarDefaultSize - auxDefaultSize,
    10,
    100
  )
  const terminalDefaultSize = terminalOpen
    ? clamp(28, terminalSizeRange.minSize, terminalSizeRange.maxSize)
    : 0
  const workspaceDefaultSize = terminalOpen ? 100 - terminalDefaultSize : 100

  return (
    <div
      ref={shellContainerRef}
      className="flex min-h-0 min-w-0 flex-1 overflow-hidden"
    >
      <ResizablePanelGroup
        id={FOLDER_SHELL_GROUP_ID}
        ref={shellGroupRef}
        direction="horizontal"
        onLayout={handleShellLayout}
      >
        <ResizablePanel
          id={FOLDER_SHELL_LEFT_PANEL_ID}
          order={1}
          defaultSize={sidebarDefaultSize}
          minSize={
            sidebarOpen
              ? sidebarSizeRange.minSize
              : collapsedSidebarSizeRange.minSize
          }
          maxSize={
            sidebarOpen
              ? sidebarSizeRange.maxSize
              : collapsedSidebarSizeRange.maxSize
          }
        >
          <div
            className="h-full min-h-0 overflow-hidden"
            inert={full || undefined}
          >
            <Sidebar />
          </div>
        </ResizablePanel>

        <ResizableHandle
          withHandle
          disabled={!sidebarOpen}
          onDragging={handleSidebarDragging}
          onKeyDownCapture={handleSidebarResizeKeyDownCapture}
          onKeyDown={handleSidebarResizeKeyDown}
          className={
            sidebarOpen ? "" : "pointer-events-none w-0 opacity-0 after:w-0"
          }
        />

        <ResizablePanel
          id={FOLDER_SHELL_MAIN_PANEL_ID}
          order={2}
          defaultSize={mainDefaultSize}
          minSize={10}
        >
          <main
            ref={mainContainerRef}
            className="flex h-full min-h-0 flex-col overflow-hidden"
          >
            <ResizablePanelGroup
              id={FOLDER_MAIN_GROUP_ID}
              ref={mainGroupRef}
              direction="vertical"
              onLayout={handleMainLayout}
            >
              <ResizablePanel
                id={FOLDER_MAIN_WORKSPACE_PANEL_ID}
                order={1}
                defaultSize={workspaceDefaultSize}
                minSize={15}
              >
                <WorkspaceContent railSlotRef={railSlotRef}>
                  {children}
                </WorkspaceContent>
              </ResizablePanel>

              <ResizableHandle
                withHandle
                disabled={!terminalOpen}
                className={
                  terminalOpen
                    ? ""
                    : "pointer-events-none h-0 opacity-0 after:h-0"
                }
              />

              <ResizablePanel
                id={FOLDER_MAIN_TERMINAL_PANEL_ID}
                order={2}
                defaultSize={terminalDefaultSize}
                minSize={terminalOpen ? terminalSizeRange.minSize : 0}
                maxSize={terminalOpen ? terminalSizeRange.maxSize : 0}
              >
                <div className="h-full min-h-0 overflow-hidden">
                  <TerminalPanel />
                </div>
              </ResizablePanel>
            </ResizablePanelGroup>
          </main>
        </ResizablePanel>

        <ResizableHandle
          withHandle
          disabled={!auxOpen}
          className={
            auxOpen ? "" : "pointer-events-none w-0 opacity-0 after:w-0"
          }
        />

        <ResizablePanel
          id={FOLDER_SHELL_RIGHT_PANEL_ID}
          order={3}
          defaultSize={auxDefaultSize}
          minSize={auxOpen ? auxSizeRange.minSize : 0}
          maxSize={auxOpen ? auxSizeRange.maxSize : 0}
        >
          <div ref={auxSlotRef} className="h-full min-h-0 overflow-hidden" />
        </ResizablePanel>
      </ResizablePanelGroup>
    </div>
  )
}

function FolderLayoutShell({ children }: { children: React.ReactNode }) {
  const apps = useWorkbenchApps()
  const isMobile = useIsMobile()
  const [auxSlot, setAuxSlot] = useState<HTMLDivElement | null>(null)
  const [auxRailSlot, setAuxRailSlot] = useState<HTMLDivElement | null>(null)
  useNewConversationBrowser()

  return (
    <div className="fixed inset-0 flex flex-col overflow-hidden bg-background text-foreground pt-[env(safe-area-inset-top)] pr-[env(safe-area-inset-right)] pb-[env(safe-area-inset-bottom)] pl-[env(safe-area-inset-left)]">
      <FolderTitleBar />
      {isMobile && (
        <div className="flex h-7 shrink-0 items-center justify-end px-3">
          <NetworkStatusBar />
        </div>
      )}
      {isMobile ? (
        <MobileFolderWorkspaceShell>{children}</MobileFolderWorkspaceShell>
      ) : (
        <div className="flex min-h-0 min-w-0 flex-1">
          <WorkbenchRail />
          <FolderWorkspaceShell
            auxSlotRef={setAuxSlot}
            railSlotRef={setAuxRailSlot}
          >
            {children}
          </FolderWorkspaceShell>
        </div>
      )}
      <MobileAuxPanel
        mobile={isMobile}
        desktopSlot={apps.full ? apps.slot : auxSlot}
        railSlot={apps.full ? null : auxRailSlot}
      />
      <AppToaster
        position="bottom-right"
        duration={TOAST_DURATION_MS}
        closeButton
      />
    </div>
  )
}

// Single chokepoint that keeps the workbench route honest: opening or switching
// to a conversation from ANY entry point (sidebar, ⌘T, search, deep links,
// branch switch, run history …) activates a tab, so leaving a non-default
// route whenever activeTabId changes covers every opener — present and future —
// without patching each call site. Re-selecting the ALREADY-active tab does not
// change activeTabId, so the interactive conversation pickers (sidebar list,
// search dialog, run history) also call openConversations() directly.
function WorkbenchRouteConversationSync() {
  const activeTabId = useTabStore((s) => s.activeTabId)
  const tabsHydrated = useTabStore((s) => s.tabsHydrated)
  const { consumeRemoteActivation } = useTabActions()
  const { openConversations } = useWorkbenchRoute()
  const prevRef = useRef(activeTabId)
  const readyRef = useRef(tabsHydrated)
  useEffect(() => {
    // 首次初始化会创建默认对话页签，不能覆盖已恢复的群聊。
    if (!readyRef.current) {
      readyRef.current = tabsHydrated
      prevRef.current = activeTabId
      return
    }
    if (prevRef.current === activeTabId) return
    prevRef.current = activeTabId
    // A remote tab snapshot that mirrors another client's focus also changes
    // activeTabId. That's not a local conversation activation, so don't hijack
    // this window into the conversations route — doing so would unmount whatever
    // non-conversation view it's on (e.g. the Automations editor + unsaved
    // edits). Local activations leave the flag false and switch as before.
    if (consumeRemoteActivation()) return
    openConversations()
  }, [activeTabId, tabsHydrated, openConversations, consumeRemoteActivation])
  return null
}

function WorkspaceLayoutInner({ children }: { children: React.ReactNode }) {
  return (
    <IywAccountProvider>
      <ModelCatalogBootstrap />
      <StartupLoginGate>
        <StartupCodexGate>
          <AppWorkspaceProvider>
            <AlertProvider>
              <GitCredentialProvider>
                <TaskProvider>
                  <AcpConnectionsProvider>
                    <DelegationProvider>
                      <ConversationStatusEventBridge />
                      <ConversationRuntimeProvider>
                        <WorkspaceProvider>
                          <BrowserProvider>
                            <InteractivePageProvider>
                              <BrowserFileMutualExclusion />
                              <TabProvider>
                                <WorkspaceDocumentTitle />
                                <TabKeysSync />
                                <DeepLinkBootstrap />
                                <NativeShareInbox />
                                <SidebarViewOptionsProvider>
                                  <WebSettingsDialog />
                                  {/* Always mounted: external-change conflicts must be
                            resolvable even with the aux file tree closed. */}
                                  <ExternalConflictDialog />
                                  <SessionStatsProvider>
                                    <SidebarProvider>
                                      <AuxPanelProvider>
                                        <TerminalProvider>
                                          <SearchDialogProvider>
                                            <AutomationsViewProvider>
                                              <WorkbenchRouteProvider>
                                                <WorkbenchRouteConversationSync />
                                                <ConversationFocusBridge />
                                                <TrayActionBridge />
                                                <PluginPresentationProvider>
                                                  <BotGroupsProvider>
                                                    <WorkbenchAppsProvider>
                                                      <FolderLayoutShell>
                                                        {children}
                                                      </FolderLayoutShell>
                                                    </WorkbenchAppsProvider>
                                                  </BotGroupsProvider>
                                                </PluginPresentationProvider>
                                              </WorkbenchRouteProvider>
                                            </AutomationsViewProvider>
                                          </SearchDialogProvider>
                                        </TerminalProvider>
                                      </AuxPanelProvider>
                                    </SidebarProvider>
                                  </SessionStatsProvider>
                                </SidebarViewOptionsProvider>
                              </TabProvider>
                            </InteractivePageProvider>
                          </BrowserProvider>
                        </WorkspaceProvider>
                      </ConversationRuntimeProvider>
                    </DelegationProvider>
                  </AcpConnectionsProvider>
                </TaskProvider>
              </GitCredentialProvider>
            </AlertProvider>
          </AppWorkspaceProvider>
        </StartupCodexGate>
      </StartupLoginGate>
    </IywAccountProvider>
  )
}

export default function WorkspaceLayout({
  children,
}: {
  children: React.ReactNode
}) {
  return (
    <Suspense>
      <RemoteConnectionGate>
        <UpdateProvider>
          <WorkspaceLayoutInner>{children}</WorkspaceLayoutInner>
        </UpdateProvider>
      </RemoteConnectionGate>
    </Suspense>
  )
}
