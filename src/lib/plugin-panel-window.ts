import {
  getActiveRemoteConnectionId,
  getShellTransport,
  isDesktop,
} from "./transport"
import {
  isSocialLeadsSlug,
  OPENFILM_STUDIO_APP_KEY,
  SOCIAL_LEADS_INBOX_KEY,
  type PluginPanelChoice,
} from "./plugin-panel"
import { createPluginWindowRelay } from "./plugin-window-relay"

// 只决定自动开窗。社媒线索沿用历史入口键，和 OpenFilm 一样默认在主窗口整页打开。
export function prefersPluginWindow(
  app: Pick<PluginPanelChoice, "appKey" | "pluginSlug">
) {
  if (
    app.appKey === SOCIAL_LEADS_INBOX_KEY &&
    isSocialLeadsSlug(app.pluginSlug)
  )
    return false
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
