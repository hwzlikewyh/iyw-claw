"use client"

import { brandVisible } from "@/lib/brand-visibility"
import { useCallback } from "react"
import { useTranslations } from "next-intl"
import { create } from "zustand"
import { toast } from "sonner"
import { isLocalDesktop, openFileDialog } from "@/lib/platform"
import { listDirectoryEntries } from "@/lib/api"
import { getTransport } from "@/lib/transport"
import { toErrorMessage } from "@/lib/app-error"
import type { FolderDetail } from "@/lib/types"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import { useTabStore } from "@/stores/tab-store"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"

const useProjectOperation = create(() => ({ pending: false }))

function recentProjectPath() {
  return useAppWorkspaceStore
    .getState()
    .allFolders.filter((folder) => folder.kind !== "chat")
    .sort((first, second) =>
      second.last_opened_at.localeCompare(first.last_opened_at)
    )[0]?.path
}

async function activateProject(folder: FolderDetail, workingDir = folder.path) {
  const backend = getTransport()
  const selected = await useTabStore
    .getState()
    .openNewConversationTab(folder.id, workingDir, {
      inheritFromActive: true,
    })
  if (backend !== getTransport()) return null
  if (selected) useTabStore.getState().syncActiveFolderId()
  console.info("[project-selection] activation finished", {
    folderId: folder.id,
    selected,
  })
  return selected
}

async function pickProject(title: string) {
  const backend = getTransport()
  const local = isLocalDesktop()
  const selected = await openFileDialog({
    directory: true,
    multiple: false,
    title,
    defaultPath: local ? recentProjectPath() : undefined,
  })
  if (!selected || backend !== getTransport()) return null
  const path = Array.isArray(selected) ? selected[0] : selected
  if (!path) return null
  if (!local) await listDirectoryEntries(path)
  if (backend !== getTransport()) return null
  const folder = await useAppWorkspaceStore.getState().openFolder(path)
  if (backend !== getTransport()) return null
  return activateProject(folder)
}

async function openCurrentProjectConversation() {
  const tabs = useTabStore.getState()
  const active = tabs.rawTabs.find((tab) => tab.id === tabs.activeTabId)
  const folder = useAppWorkspaceStore
    .getState()
    .allFolders.find((entry) => entry.id === active?.folderId)
  if (folder && folder.kind !== "chat" && !active?.isChat) {
    return activateProject(folder, active?.workingDir ?? folder.path)
  }
  tabs.openChatModeTab()
  return true
}

function useProjectRunner() {
  const t = useTranslations("SidebarDesign")
  const { openConversations } = useWorkbenchRoute()
  return useCallback(
    async (operation: () => Promise<boolean | null>) => {
      if (useProjectOperation.getState().pending) return false
      useProjectOperation.setState({ pending: true })
      const backend = getTransport()
      try {
        const selected = await operation()
        if (backend !== getTransport() || selected === null) return false
        if (!selected) {
          toast.error(t("projectSelectionFailed"))
          return false
        }
        openConversations()
        return true
      } catch (error) {
        const message = toErrorMessage(error)
        console.error("[project-selection] operation failed", { message })
        if (backend === getTransport()) {
          toast.error(t("folderFailed", { message }))
        }
        return false
      } finally {
        useProjectOperation.setState({ pending: false })
      }
    },
    [openConversations, t]
  )
}

export function useProjectActions() {
  const t = useTranslations("SidebarDesign")
  const pending = useProjectOperation((state) => state.pending)
  const run = useProjectRunner()
  const addProject = useCallback(
    () =>
      !brandVisible("projects.add") ? Promise.resolve(false) : run(() =>
        pickProject(t(isLocalDesktop() ? "addProject" : "remoteProjectPath"))
      ),
    [run, t]
  )
  const selectProject = useCallback(
    (folder: FolderDetail) => run(() => activateProject(folder)),
    [run]
  )
  const newConversation = useCallback(
    () => brandVisible("conversations.new") ? run(openCurrentProjectConversation) : Promise.resolve(false),
    [run]
  )
  return { pending, addProject, selectProject, newConversation }
}
