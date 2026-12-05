import { useEffect, useEffectEvent } from "react"
import { toast } from "sonner"
import { usePluginComposerContext } from "@/lib/plugin-composer-context"
import { useIywAccount } from "@/contexts/iyw-account-context"
import type { PluginPanelChoice } from "@/lib/plugin-panel"
import { requestPluginApplicationOpen } from "@/lib/plugin-preparation-events"
import {
  nativePluginWindowView,
  postNativePluginWindow,
} from "@/lib/native-plugin-window"

type OpenRequest = {
  view: string
  plugin: {
    pluginId: string
    pluginSlug: string
    version: string
    appKey?: string
  }
}
type NativeWindow = Window & { __IYW_PLUGIN_OPEN__?: OpenRequest }
type Context = {
  tabId: string | null
  choices: PluginPanelChoice[]
  loading: boolean
  catalogError: string
  open: (app: PluginPanelChoice) => Promise<void>
}

export function useNativePluginOpen(context: Context) {
  const { status } = useIywAccount()
  const receive = useEffectEvent(() => {
    const host = window as NativeWindow
    const request = host.__IYW_PLUGIN_OPEN__
    if (!request || !context.tabId || context.loading || status === "checking")
      return
    delete host.__IYW_PLUGIN_OPEN__
    if (request.view !== new URLSearchParams(location.search).get("view"))
      return
    if (status !== "authenticated") {
      toast.error("请先登录原助理后再打开插件")
      return
    }
    if (context.catalogError) {
      toast.error(context.catalogError)
      return
    }
    const app = referencedApp(request.plugin, context)
    if (app && !requestPluginApplicationOpen(app)) void context.open(app)
  })
  useEffect(() => {
    const open = () => receive()
    window.addEventListener("gpui-plugin-open", open)
    open()
    if (nativePluginWindowView()) postNativePluginWindow("pluginOpenReady")
    return () => window.removeEventListener("gpui-plugin-open", open)
  }, [
    context.tabId,
    context.choices,
    context.loading,
    context.catalogError,
    status,
  ])
}

function referencedApp(plugin: OpenRequest["plugin"], context: Context) {
  const choices = context.choices.filter(
    (app) =>
      app.pluginSlug === plugin.pluginSlug && app.pluginId === plugin.pluginId
  )
  if (!choices.length) {
    toast.error("该插件没有可直接打开的界面，请在插件列表查看安装状态")
    return null
  }
  const installed = choices.filter((app) => app.version === plugin.version)
  if (!installed.length) {
    toast.error("插件安装版本已变化，请重新选择插件")
    return null
  }
  const exact =
    plugin.appKey && installed.find((app) => app.appKey === plugin.appKey)
  if (exact) return exact
  const previous = usePluginComposerContext
    .getState()
    .entries[
      context.tabId!
    ]?.plugins?.find((app) => app.pluginSlug === plugin.pluginSlug)
  const remembered =
    previous?.pluginSlug === plugin.pluginSlug
      ? installed.find((app) => app.appKey === previous.appKey)
      : undefined
  if (remembered) return remembered
  if (installed.length === 1) return installed[0]
  toast.info("该插件有多个界面，请在插件列表选择要打开的页面")
  return null
}
