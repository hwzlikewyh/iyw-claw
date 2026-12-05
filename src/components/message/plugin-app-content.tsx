"use client"

import { useEffect, useState } from "react"
import { Maximize2, Minimize2, PanelRightOpen, RefreshCw } from "lucide-react"
import { useTranslations } from "next-intl"
import { useAuxPanelContext } from "@/contexts/aux-panel-context"
import {
  usePluginPanelRegistry,
  type PluginPanelReference,
} from "@/stores/plugin-panel-registry"
import { Button } from "@/components/ui/button"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"
import { PluginAppHost } from "./plugin-app-host"
import { usePluginAppState } from "./use-plugin-app-state"

type PluginAppContentProps = {
  instanceId: string
  toolCallId: string
  conversationId: number
  nativeView?: string
}

export function PluginAppContent({
  instanceId,
  toolCallId,
  conversationId,
  nativeView,
}: PluginAppContentProps) {
  const t = useTranslations("Folder.chat.contentParts.pluginApp")
  const [inlineReady, setInlineReady] = useState(false)
  const { state, fullscreen, setFullscreen, retry } = usePluginAppState(
    instanceId,
    conversationId,
    t("unavailable")
  )
  const matchingPanel = usePluginPanelRegistry((registry) =>
    state.status === "ready"
      ? registry.panels.find(
          (panel) =>
            panel.conversationId === conversationId &&
            panel.pluginSlug === state.launch.pluginSlug &&
            panel.pluginVersion === state.launch.pluginVersion &&
            panel.resourceUri === state.launch.resourceUri
        )
      : undefined
  )

  useEffect(() => {
    if (!fullscreen) return
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setFullscreen(false)
    }
    window.addEventListener("keydown", onKeyDown)
    return () => window.removeEventListener("keydown", onKeyDown)
  }, [fullscreen, setFullscreen])

  useEffect(() => {
    const ipc = (window as Window & { ipc?: { postMessage: (message: string) => void } }).ipc
    if (!nativeView || !ipc) return
    ipc.postMessage(JSON.stringify({ view: nativeView, instanceId, conversationId, fullscreen }))
    const leave = () => setFullscreen(false)
    window.addEventListener("gpui-inline-exit", leave)
    return () => window.removeEventListener("gpui-inline-exit", leave)
  }, [nativeView, instanceId, conversationId, fullscreen, setFullscreen])

  if (state.status === "loading") {
    return (
      <div className="h-[360px] w-full animate-pulse rounded-md border bg-muted/20" />
    )
  }

  if (state.status === "error") {
    return (
      <div className="flex min-h-24 items-center justify-between gap-3 rounded-md border px-3 py-2 text-xs text-muted-foreground">
        <span className="min-w-0">{state.message}</span>
        <Tooltip>
          <TooltipTrigger asChild>
            <Button size="icon-xs" variant="ghost" onClick={() => void retry()}>
              <RefreshCw className="size-3.5" />
              <span className="sr-only">{t("retry")}</span>
            </Button>
          </TooltipTrigger>
          <TooltipContent>{t("retry")}</TooltipContent>
        </Tooltip>
      </div>
    )
  }

  // 已开始使用的消息内编辑器继续保留，避免新面板挂载时丢失未保存内容。
  if (matchingPanel && !inlineReady) {
    return <PluginPanelLink panel={matchingPanel} />
  }

  return (
    <div
      data-plugin-app-instance={instanceId}
      data-tool-call-id={toolCallId}
      role={fullscreen ? "dialog" : undefined}
      aria-modal={fullscreen || undefined}
      aria-label={fullscreen ? t("fullscreen") : undefined}
      className={
        fullscreen
          ? "fixed inset-0 z-50 w-full bg-background p-3"
          : "relative w-full overflow-hidden rounded-md border bg-background"
      }
    >
      <PluginAppHost
        html={state.html}
        launch={state.launch}
        hostVersion={state.hostVersion}
        resourceMeta={state.resourceMeta}
        onReady={() => setInlineReady(true)}
        displayMode={fullscreen ? "fullscreen" : "inline"}
        onDisplayModeRequest={(mode) => {
          setFullscreen(mode === "fullscreen")
          return mode
        }}
      />
      <Tooltip>
        <TooltipTrigger asChild>
          <Button
            size="icon-xs"
            variant="secondary"
            className="absolute right-2 top-2"
            onClick={() => setFullscreen((value) => !value)}
          >
            {fullscreen ? (
              <Minimize2 className="size-3.5" />
            ) : (
              <Maximize2 className="size-3.5" />
            )}
            <span className="sr-only">
              {fullscreen ? t("inline") : t("fullscreen")}
            </span>
          </Button>
        </TooltipTrigger>
        <TooltipContent>
          {fullscreen ? t("inline") : t("fullscreen")}
        </TooltipContent>
      </Tooltip>
    </div>
  )
}

function PluginPanelLink({ panel }: { panel: PluginPanelReference }) {
  const t = useTranslations("PluginPanels")
  const { openTab } = useAuxPanelContext()
  return (
    <div className="flex min-h-14 items-center justify-between gap-3 rounded-md border px-3 py-2">
      <span className="min-w-0 truncate text-xs text-muted-foreground">
        {panel.label}
      </span>
      <Button
        size="xs"
        variant="outline"
        className="shrink-0"
        onClick={() => openTab(`app:${panel.id}`)}
      >
        <PanelRightOpen className="size-3.5" />
        {t("openNamed", { name: panel.label })}
      </Button>
    </div>
  )
}
