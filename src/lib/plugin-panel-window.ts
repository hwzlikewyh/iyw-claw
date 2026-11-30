import { getActiveRemoteConnectionId, getShellTransport } from "./transport"
import { OPENFILM_STUDIO_APP_KEY, type PluginPanelChoice } from "./plugin-panel"
import { createPluginWindowRelay } from "./plugin-window-relay"
import {
  nativePluginWindowView,
  openNativePluginWindow,
  postNativePluginWindow,
} from "./native-plugin-window"

export async function openPluginPanelWindow(
  app: PluginPanelChoice,
  conversationId: number | null
) {
  if (nativePluginWindowView())
    return openNativePluginWindow(app, conversationId)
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
  if (nativePluginWindowView()) {
    postNativePluginWindow("pluginWindowReady", { error })
    return Promise.resolve()
  }
  return getShellTransport().call("plugin_panel_window_ready", { error })
}
