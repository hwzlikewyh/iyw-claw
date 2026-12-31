"use client"

import { useCallback, useEffect } from "react"
import { PanelRight, Search, Settings, SquareTerminal } from "lucide-react"
import { toast } from "sonner"
import { toErrorMessage } from "@/lib/app-error"
import { useTranslations } from "next-intl"
import { useActiveFolder } from "@/contexts/active-folder-context"
import { isLocalDesktop } from "@/lib/platform"
import { openSettingsWindow } from "@/lib/api"
import { Button } from "@/components/ui/button"
import { AppIcon } from "@/components/app-icon"
import { useSidebarContext } from "@/contexts/sidebar-context"
import { useRightPanelToggle } from "@/hooks/use-right-panel-toggle"
import { useTerminalContext } from "@/contexts/terminal-context"
import { useProjectActions } from "./use-new-project"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { useSearchDialog } from "@/contexts/search-dialog-context"
import { useIsMac } from "@/hooks/use-is-mac"
import { useShortcutSettings } from "@/hooks/use-shortcut-settings"
import {
  formatShortcutLabel,
  matchShortcutEvent,
} from "@/lib/keyboard-shortcuts"
import { AppTitleBar } from "./app-title-bar"
import { AnnouncementButton } from "@/components/announcements/announcement-button"
import { AccountWorkspaceSwitch } from "@/components/account/account-workspace-switch"
import { BranchDropdown } from "./branch-dropdown"
import { TitleBarUpdateControl } from "./title-bar-update-control"
import { BrowserTitleButton } from "./folder-title-bar-browser-button"
import { NetworkStatusBar } from "./network-status-bar"
import { SearchCommandDialog } from "@/components/conversations/search-command-dialog"
import { useIsMobile } from "@/hooks/use-mobile"
import { useWorkbenchApps } from "@/components/workbench/apps/provider"
import { useBrowser } from "@/contexts/browser-context"
import { useBrowserVisibility } from "@/hooks/use-browser-visibility"
import packageJson from "../../../package.json"
import { APP_NAME } from "@/lib/brand"

const APP_BRAND_WITH_VERSION = `${APP_NAME} v${packageJson.version}`

function SettingsButton({
  mobile,
  label,
  open,
}: {
  mobile: boolean
  label: string
  open: () => void
}) {
  return (
    <Button
      variant="ghost"
      size="icon"
      className={mobile ? "size-8" : "size-6 hover:text-foreground/80"}
      onClick={open}
      title={label}
      aria-label={label}
    >
      <Settings className={mobile ? "size-4" : "size-3.5"} />
    </Button>
  )
}

export function FolderTitleBar() {
  const tTitleBar = useTranslations("Folder.folderTitleBar")
  const tAccount = useTranslations("SidebarDesign")
  const { newConversation } = useProjectActions()
  const { full, setDialog: showDialog, select } = useWorkbenchApps()
  const { activeFolder } = useActiveFolder()
  const { toggle } = useSidebarContext()
  const { isOpen: auxPanelOpen, toggle: toggleAuxPanel } = useRightPanelToggle()
  const { toggle: toggleTerminal } = useTerminalContext()
  const isMac = useIsMac()
  const { shortcuts } = useShortcutSettings()
  // 标题栏按钮和快捷键共用同一个查找弹窗。
  const { open: searchOpen, setOpen: setSearchOpen } = useSearchDialog()
  const browserVisible = useBrowserVisibility()
  const {
    isOpen: sharedBrowserOpen,
    state: browserState,
    toggleBrowser,
  } = useBrowser()
  const visible = useBrandVisibility()
  const searchLabel = tTitleBar("withShortcut", {
    label: tTitleBar("search"),
    shortcut: formatShortcutLabel(shortcuts.toggle_search, isMac),
  })
  const settingsLabel = tTitleBar("withShortcut", {
    label: tTitleBar("openSettings"),
    shortcut: formatShortcutLabel(shortcuts.open_settings, isMac),
  })
  const auxPanelLabel = tTitleBar("withShortcut", {
    label: tTitleBar("toggleAuxPanel"),
    shortcut: formatShortcutLabel(shortcuts.toggle_aux_panel, isMac),
  })

  const handleOpenSettings = useCallback(() => {
    openSettingsWindow("appearance").catch((err) => {
      console.error("[FolderTitleBar] failed to open settings", {
        page: "appearance",
        reason: err instanceof Error ? err.name : typeof err,
      })
      toast.error(tAccount("actionFailed", { message: toErrorMessage(err) }))
    })
  }, [tAccount])

  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      if (visible("search") && matchShortcutEvent(e, shortcuts.toggle_search)) {
        e.preventDefault()
        setSearchOpen((prev) => !prev)
        return
      }
      if (matchShortcutEvent(e, shortcuts.toggle_sidebar)) {
        e.preventDefault()
        if (full) select("work")
        else toggle()
        return
      }
      if (
        !full &&
        visible("aux-panel") &&
        matchShortcutEvent(e, shortcuts.toggle_aux_panel)
      ) {
        e.preventDefault()
        toggleAuxPanel()
        return
      }
      if (matchShortcutEvent(e, shortcuts.new_conversation)) {
        e.preventDefault()
        void newConversation()
        return
      }
      if (
        visible("projects.add") &&
        matchShortcutEvent(e, shortcuts.open_folder)
      ) {
        e.preventDefault()
        showDialog({ kind: "project" })
        return
      }
      if (
        visible("settings") &&
        matchShortcutEvent(e, shortcuts.open_settings)
      ) {
        e.preventDefault()
        handleOpenSettings()
      }
    }
    document.addEventListener("keydown", handleKeyDown)
    return () => document.removeEventListener("keydown", handleKeyDown)
  }, [
    full,
    select,
    showDialog,
    handleOpenSettings,
    newConversation,
    setSearchOpen,
    shortcuts,
    visible,
    toggle,
    toggleAuxPanel,
  ])

  const isMobile = useIsMobile()
  return (
    <>
      <AppTitleBar
        left={
          <div className="flex h-8 min-w-0 flex-1 items-center gap-6">
            <div
              data-tauri-drag-region
              className="flex shrink-0 items-center gap-1.5 whitespace-nowrap text-xs font-semibold text-foreground/80"
            >
              <AppIcon className="pointer-events-none size-4 shrink-0" />
              <span data-tauri-drag-region className="max-[440px]:sr-only">
                {isMobile ? APP_NAME : APP_BRAND_WITH_VERSION}
              </span>
            </div>
            {!full && !isMobile && <BranchDropdown />}
            <div data-tauri-drag-region className="h-8 flex-1" />
          </div>
        }
        right={
          <div className="flex min-w-0 items-center gap-2 max-md:gap-1 max-md:[&>button:first-child]:max-w-[24vw]">
            <AccountWorkspaceSwitch mobile={isMobile} />
            {!full && visible("aux-panel") && (
              <Button
                variant="ghost"
                size="icon"
                className={
                  isMobile
                    ? "size-8"
                    : "size-6 hover:text-foreground/80 aria-pressed:bg-accent"
                }
                onClick={toggleAuxPanel}
                title={auxPanelLabel}
                aria-label={auxPanelLabel}
                aria-pressed={auxPanelOpen}
              >
                <PanelRight className={isMobile ? "size-4" : "size-3.5"} />
              </Button>
            )}
            {visible("search") && (
              <Button
                variant="ghost"
                size="icon"
                className={
                  isMobile ? "size-8" : "size-6 hover:text-foreground/80"
                }
                onClick={() => setSearchOpen(true)}
                title={searchLabel}
                aria-label={searchLabel}
                aria-expanded={searchOpen}
                aria-haspopup="dialog"
              >
                <Search className={isMobile ? "size-4" : "size-3.5"} />
              </Button>
            )}
            {visible("settings") && (
              <SettingsButton
                mobile={isMobile}
                label={settingsLabel}
                open={handleOpenSettings}
              />
            )}
            <TitleBarUpdateControl mobile={isMobile} />
            <AnnouncementButton key="announcements" mobile={isMobile} />
            {!full &&
              browserVisible &&
              isLocalDesktop() &&
              browserState?.capability.supported && (
                <BrowserTitleButton
                  active={sharedBrowserOpen}
                  status={browserState.runtime.status}
                  label={tTitleBar("browser")}
                  onClick={() => void toggleBrowser()}
                  mobile={isMobile}
                />
              )}
            {isMobile && !full && visible("terminal") && (
              <Button
                variant="ghost"
                size="icon"
                className="size-8"
                onClick={toggleTerminal}
                disabled={!activeFolder}
                title={tTitleBar("toggleTerminal")}
                aria-label={tTitleBar("toggleTerminal")}
              >
                <SquareTerminal />
              </Button>
            )}
            {(!isMobile || full) && <NetworkStatusBar />}
          </div>
        }
      />
      <SearchCommandDialog
        open={visible("search") && searchOpen}
        onOpenChange={setSearchOpen}
      />
    </>
  )
}
