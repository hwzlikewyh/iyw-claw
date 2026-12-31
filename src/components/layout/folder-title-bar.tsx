"use client"

import { useCallback, useEffect } from "react"
import {
  EllipsisVertical,
  Menu,
  PanelRight,
  Search,
  Settings,
  SquareTerminal,
} from "lucide-react"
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
import { NewFolderDropdown } from "./new-folder-dropdown"
import { TitleBarUpdateControl } from "./title-bar-update-control"
import { BrowserTitleButton } from "./folder-title-bar-browser-button"
import { NetworkStatusBar } from "./network-status-bar"
import { SearchCommandDialog } from "@/components/conversations/search-command-dialog"
import { useIsMobile } from "@/hooks/use-mobile"
import { useOptionalApps } from "@/components/workbench/apps/provider"
import { useBrowser } from "@/contexts/browser-context"
import { useBrowserVisibility } from "@/hooks/use-browser-visibility"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import packageJson from "../../../package.json"
import { APP_NAME } from "@/lib/brand"

const APP_BRAND_WITH_VERSION = `${APP_NAME} v${packageJson.version}`

export function FolderTitleBar() {
  const tTitleBar = useTranslations("Folder.folderTitleBar")
  const { addProject: handleOpenFolder, newConversation } = useProjectActions()
  const showDialog = useOptionalApps()?.setDialog
  const { activeFolder } = useActiveFolder()
  const { toggle } = useSidebarContext()
  const { isOpen: auxPanelOpen, toggle: toggleAuxPanel } = useRightPanelToggle()
  const { toggle: toggleTerminal } = useTerminalContext()
  const isMac = useIsMac()
  const { shortcuts } = useShortcutSettings()
  // Search open-state is shared (see search-dialog-context): this always-mounted
  // title bar owns the trigger, dialog, and the ⌘K shortcut.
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
  const auxPanelLabel = tTitleBar("withShortcut", {
    label: tTitleBar("toggleAuxPanel"),
    shortcut: formatShortcutLabel(shortcuts.toggle_aux_panel, isMac),
  })

  const handleOpenSettings = useCallback(() => {
    openSettingsWindow("appearance").catch((err) => {
      console.error("[FolderTitleBar] failed to open settings:", err)
    })
  }, [])

  useEffect(() => {
    function handleKeyDown(e: KeyboardEvent) {
      if (visible("search") && matchShortcutEvent(e, shortcuts.toggle_search)) {
        e.preventDefault()
        setSearchOpen((prev) => !prev)
        return
      }
      if (matchShortcutEvent(e, shortcuts.toggle_sidebar)) {
        e.preventDefault()
        toggle()
        return
      }
      if (visible("aux-panel") && matchShortcutEvent(e, shortcuts.toggle_aux_panel)) {
        e.preventDefault()
        toggleAuxPanel()
        return
      }
      if (matchShortcutEvent(e, shortcuts.new_conversation)) {
        e.preventDefault()
        void newConversation()
        return
      }
      if (matchShortcutEvent(e, shortcuts.open_folder)) {
        e.preventDefault()
        if (showDialog) showDialog({ kind: "project" })
        else void handleOpenFolder()
        return
      }
      if (matchShortcutEvent(e, shortcuts.open_settings)) {
        e.preventDefault()
        handleOpenSettings()
      }
    }
    document.addEventListener("keydown", handleKeyDown)
    return () => document.removeEventListener("keydown", handleKeyDown)
  }, [
    handleOpenFolder,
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
          isMobile ? (
            <div className="flex min-w-0 items-center gap-2">
              <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8 shrink-0"
                onClick={toggle}
              >
                <Menu className="h-4 w-4" />
              </Button>
              <NewFolderDropdown />
              <BranchDropdown />
            </div>
          ) : (
            <div className="flex h-8 flex-1 items-center gap-6">
              <div
                data-tauri-drag-region
                className="flex shrink-0 items-center gap-1.5 whitespace-nowrap text-xs font-semibold text-foreground/80"
              >
                <AppIcon className="pointer-events-none size-4 shrink-0" />
                <span data-tauri-drag-region>{APP_BRAND_WITH_VERSION}</span>
              </div>
              <BranchDropdown />
              <div data-tauri-drag-region className="h-8 flex-1" />
            </div>
          )
        }
        right={
          isMobile ? (
            <div className="flex items-center gap-1">
              <AccountWorkspaceSwitch mobile />
              <TitleBarUpdateControl mobile />
              <AnnouncementButton key="announcements" mobile />
              {visible("aux-panel") && (<Button
                variant="ghost"
                size="icon"
                className="h-8 w-8"
                onClick={toggleAuxPanel}
                title={auxPanelLabel}
                aria-label={auxPanelLabel}
                aria-pressed={auxPanelOpen}
              >
                <PanelRight className="h-4 w-4" />
              </Button>)}
              {browserVisible &&
              isLocalDesktop() &&
              browserState?.capability.supported ? (
                <BrowserTitleButton
                  active={sharedBrowserOpen}
                  status={browserState?.runtime.status}
                  label={tTitleBar("browser")}
                  onClick={() => void toggleBrowser()}
                  mobile
                />
              ) : null}
              {visible("search") && <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8"
                onClick={() => setSearchOpen(true)}
                title={searchLabel}
                aria-label={searchLabel}
              >
                <Search className="h-4 w-4" />
              </Button>}
              {(visible("terminal") || visible("settings")) && <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button variant="ghost" size="icon" className="h-8 w-8">
                    <EllipsisVertical className="h-4 w-4" />
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  {visible("terminal") && (<DropdownMenuItem
                    onClick={() => toggleTerminal()}
                    disabled={!activeFolder}
                  >
                    <SquareTerminal className="h-3.5 w-3.5" />
                    {tTitleBar("toggleTerminal")}
                  </DropdownMenuItem>)}
                  {visible("settings") && <DropdownMenuItem onClick={handleOpenSettings}>
                    <Settings className="h-3.5 w-3.5" />
                    {tTitleBar("openSettings")}
                  </DropdownMenuItem>}
                </DropdownMenuContent>
              </DropdownMenu>}
            </div>
          ) : (
            <div className="flex items-center gap-2">
              <AccountWorkspaceSwitch />
              {visible("aux-panel") && (<Button
                variant="ghost"
                size="icon"
                className={`h-6 w-6 hover:text-foreground/80 ${auxPanelOpen ? "bg-accent" : ""}`}
                onClick={toggleAuxPanel}
                title={auxPanelLabel}
                aria-label={auxPanelLabel}
                aria-pressed={auxPanelOpen}
              >
                <PanelRight className="h-3.5 w-3.5" />
              </Button>)}
              <TitleBarUpdateControl />
              <AnnouncementButton key="announcements" />
              {browserVisible &&
              isLocalDesktop() &&
              browserState?.capability.supported ? (
                <BrowserTitleButton
                  active={sharedBrowserOpen}
                  status={browserState?.runtime.status}
                  label={tTitleBar("browser")}
                  onClick={() => void toggleBrowser()}
                />
              ) : null}
              {!showDialog && visible("search") && (
                <Button
                  variant="ghost"
                  size="icon"
                  className="h-6 w-6 hover:text-foreground/80"
                  onClick={() => setSearchOpen(true)}
                  title={searchLabel}
                  aria-label={searchLabel}
                >
                  <Search className="h-3.5 w-3.5" />
                </Button>
              )}
              <NetworkStatusBar />
            </div>
          )
        }
      />
      <SearchCommandDialog open={visible("search") && searchOpen} onOpenChange={setSearchOpen} />
    </>
  )
}
