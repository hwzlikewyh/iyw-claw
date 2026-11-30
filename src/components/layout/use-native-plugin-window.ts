import { useEffect, useEffectEvent, useLayoutEffect } from "react"
import {
  nativePluginWindowView,
  postNativePluginWindow,
} from "@/lib/native-plugin-window"
import { registerNativePluginModel } from "@/lib/native-plugin-model"
import { requestPluginAppTeardown } from "@/lib/plugin-app-teardown"
import { getTransport } from "@/lib/transport"
import { usePluginCloseConfirmation } from "./plugin-close-confirmation"
import type { McpPluginPanelTab } from "./use-plugin-panel-tabs"

export function useNativePluginWindowModel(conversation: number) {
  useLayoutEffect(() => {
    const view = nativePluginWindowView()
    if (view)
      return registerNativePluginModel({
        view,
        tab: view,
        conversation,
        detached: true,
      })
  }, [conversation])
}

export function useNativePluginWindowClose(
  tab: McpPluginPanelTab,
  unavailable: boolean
) {
  const confirmation = usePluginCloseConfirmation(async (id, force) => {
    if (!unavailable) {
      if (!force && !(await requestPluginAppTeardown(id))) return false
      await getTransport().call("plugin_app_teardown", {
        request: { instanceId: id, conversationId: tab.conversationId },
      })
    }
    postNativePluginWindow("closePluginWindow")
    return true
  })
  const requestClose = useEffectEvent(() => confirmation.request(tab.id))
  useEffect(() => {
    if (!nativePluginWindowView()) return
    const close = () => requestClose()
    window.addEventListener("gpui-plugin-close", close)
    postNativePluginWindow("pluginCloseGuard", { instance: tab.id })
    return () => window.removeEventListener("gpui-plugin-close", close)
  }, [tab.id])
  return confirmation.dialog
}
