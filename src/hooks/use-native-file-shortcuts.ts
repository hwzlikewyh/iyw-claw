"use client"

import { useEffect, useEffectEvent } from "react"
import {
  useWorkspaceActions,
  useWorkspaceView,
} from "@/contexts/workspace-context"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import { toast } from "sonner"

/** 原生工作台转发操作，仍由文件面板处理未保存文件及关闭流程。 */
export function useNativeFileShortcuts(view: string) {
  const { closeAllFileTabs, openFilePreview } = useWorkspaceActions()
  const route = useWorkbenchRoute()
  const { mode, activePane, filesMaximized } = useWorkspaceView()
  const close = useEffectEvent((event: Event) => {
    const detail = (event as CustomEvent<{ view?: string }>).detail
    if (
      detail?.view === view &&
      mode === "fusion" &&
      (activePane === "files" || filesMaximized)
    ) {
      closeAllFileTabs()
    }
  })
  const open = useEffectEvent(() => {
    const host = window as Window & {
      __IYW_OPEN_FILE__?: { view: string; path: string }
    }
    const request = host.__IYW_OPEN_FILE__
    if (!request || request.view !== view || !request.path) return
    delete host.__IYW_OPEN_FILE__
    route.openConversations()
    void openFilePreview(request.path).catch((error: unknown) => {
      console.error("[native-file] open failed", { error })
      toast.error("打开成果失败，请重试")
    })
  })
  useEffect(() => {
    window.addEventListener("gpui-close-file-tabs", close)
    window.addEventListener("gpui-open-file", open)
    open()
    return () => {
      window.removeEventListener("gpui-close-file-tabs", close)
      window.removeEventListener("gpui-open-file", open)
    }
  }, [])
}
