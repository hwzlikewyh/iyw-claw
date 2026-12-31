import { useEffect, useEffectEvent, useRef } from "react"
import { useTabStore } from "@/stores/tab-store"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import type { AppEntry } from "./entries"

// 只在主工作台的首次启动尝试一次。用户已操作、深链和恢复中的群聊优先。
export function useLaunchHome(
  ready: boolean,
  entry: AppEntry | undefined,
  open: (item: AppEntry) => void
) {
  const attempted = useRef(false)
  const { isConversations } = useWorkbenchRoute()
  const hydrated = useTabStore((s) => s.tabsHydrated && !!s.activeTabId)
  const foldersReady = useAppWorkspaceStore((s) => s.foldersHydrated)
  const activate = useEffectEvent(open)
  useEffect(() => {
    const ignore = () => {
      attempted.current = true
    }
    document.addEventListener("pointerdown", ignore, true)
    document.addEventListener("keydown", ignore, true)
    return () => {
      document.removeEventListener("pointerdown", ignore, true)
      document.removeEventListener("keydown", ignore, true)
    }
  }, [])
  useEffect(() => {
    if (!ready || !hydrated || !foldersReady || attempted.current) return
    const timer = requestAnimationFrame(() => {
      if (attempted.current) return
      attempted.current = true
      if (!isConversations || location.search || location.hash || !entry) return
      if (entry.mode === "project" && !entry.project) return
      activate(entry)
    })
    return () => cancelAnimationFrame(timer)
  }, [ready, hydrated, foldersReady, isConversations, entry])
}
