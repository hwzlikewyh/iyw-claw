import {
  getActiveRemoteConnectionId,
  getShellTransport,
  isDesktop,
} from "./transport"
import { OPENFILM_STUDIO_APP_KEY, type PluginPanelChoice } from "./plugin-panel"
import { createPluginWindowRelay } from "./plugin-window-relay"

// 独立窗口由插件声明，旧面板仍由使用者主动移窗。
export function prefersPluginWindow(app: Pick<PluginPanelChoice, "appKey">) {
  return (
    isDesktop() && /^workbench-(single|project|page)-window-.+/.test(app.appKey)
  )
}

export async function openPluginPanelWindow(
  app: PluginPanelChoice,
  conversationId: number | null
) {
  const relay =
    conversationId == null || app.appKey === OPENFILM_STUDIO_APP_KEY
      ? null
      : createPluginWindowRelay(conversationId)
  try {
    return await getShellTransport().call<string>(
      "open_plugin_panel_window",
      {
        request: {
          conversationId,
          pluginSlug: app.pluginSlug,
          appKey: app.appKey,
          expectedVersion: app.version,
          label: app.label,
          relayId: relay?.id ?? "",
        },
        remoteConnectionId: getActiveRemoteConnectionId(),
      },
      { timeoutMs: 800_000 }
    )
  } catch (error) {
    relay?.dispose()
    throw error
  }
}

export function reportPluginWindowReady(error: string | null = null) {
  return getShellTransport().call("plugin_panel_window_ready", { error })
}
