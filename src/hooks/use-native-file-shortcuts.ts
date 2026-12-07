"use client"

import { useEffect, useEffectEvent } from "react"
import {
  useWorkspaceActions,
  useWorkspaceView,
} from "@/contexts/workspace-context"

/** 原生工作台转发操作，仍由文件面板处理未保存文件及关闭流程。 */
export function useNativeFileShortcuts(view: string) {
  const { closeAllFileTabs } = useWorkspaceActions()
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
  useEffect(() => {
    window.addEventListener("gpui-close-file-tabs", close)
    return () => window.removeEventListener("gpui-close-file-tabs", close)
  }, [])
}
