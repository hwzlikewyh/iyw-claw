import type { pluginAppMessage, PluginAppResourceMeta } from "@/lib/api"
import { getTransport } from "@/lib/transport"
import type { PluginDownloadHandler } from "@/lib/plugin-app-download"
import {
  PluginAppBridge,
  type PluginAppLaunch,
  type PluginAppMessage,
} from "@/lib/plugin-app-bridge"
import {
  initializeFrame,
  displayModeResult,
  openLink,
  resizeFrame,
  unsupported,
  sendToolData,
} from "./plugin-app-protocol"
import {
  AUTHORIZE_WINDOW_MESSAGE,
  currentPluginWindow,
  sendWindowMessage,
  usesCurrentPluginWindow,
  windowToolResult,
  WINDOW_CONTEXT_TOOL,
} from "./plugin-app-window"
import { confirmSocialRead } from "./plugin-social-confirm"
import { socialPlan } from "./plugin-social-plan"
import { socialCatalog, suggestWithModel } from "./plugin-social-models"
import { notifyPluginAssistantMessage } from "@/lib/plugin-preparation-events"
type DisplayMode = "inline" | "fullscreen"
export type MessageContext = {
  message: PluginAppMessage
  launch: PluginAppLaunch
  html: string
  hostVersion: string
  resourceMeta?: PluginAppResourceMeta
  bridge: PluginAppBridge
  transport: ReturnType<typeof getTransport>
  panel: boolean
  download: PluginDownloadHandler
  currentDisplayMode: () => DisplayMode
  requestDisplayMode: (mode: DisplayMode) => DisplayMode
}

export function createBridge(input: {
  iframe: HTMLIFrameElement
  launch: PluginAppLaunch
  html: string
  hostVersion: string
  resourceMeta?: PluginAppResourceMeta
  transport: ReturnType<typeof getTransport>
  panel: boolean
  download: PluginDownloadHandler
  payload: () => Record<string, unknown>
  onInitialized: () => void
  onFailure: () => void
  currentDisplayMode: () => DisplayMode
  requestDisplayMode: (mode: DisplayMode) => DisplayMode
}): PluginAppBridge {
  let bridge: PluginAppBridge | null = null
  bridge = new PluginAppBridge(
    (message) => routeMessage({ ...input, message, bridge: bridge! }),
    () => {
      input.onInitialized()
      if (bridge) sendToolData(bridge, input.payload())
    },
    input.onFailure
  )
  return bridge
}

async function routeMessage(
  context: MessageContext & { iframe: HTMLIFrameElement }
) {
  if (context.message.method === "ui/initialize") {
    const authorized = await authorizeMessage(context)
    return authorized.error
      ? authorized
      : {
          accepted: true,
          result: initializeFrame(context),
        }
  }
  if (context.message.method === "ui/request-display-mode") {
    const authorized = await authorizeMessage(context)
    return authorized.error
      ? authorized
      : { accepted: true, result: displayModeResult(context) }
  }
  if (context.message.method === "ui/open-link") {
    return openLink(context.message, await authorizeMessage(context))
  }
  if (context.message.method === "ui/download-file") {
    const authorize = async () => {
      const result = await authorizeMessage(context, {})
      return result.accepted && !result.error
    }
    if (!(await authorize()))
      return unsupported("Plugin export is no longer authorized", -32000)
    return context.download({
      params: context.message.params,
      transport: context.transport,
      authorize,
    })
  }
  if (context.message.method === "ui/notifications/sandbox-proxy-ready") {
    const authorized = await authorizeMessage(context)
    if (authorized.error) return authorized
    return context.bridge.sendResourceReady(context.html, context.resourceMeta)
      ? { accepted: true, result: {} }
      : unsupported("Plugin app resource is too large", -32000)
  }
  if (context.message.method === "ui/notifications/request-teardown") {
    const authorized = await authorizeMessage(context)
    return authorized.error ? authorized : { accepted: true, result: {} }
  }
  if (context.message.method === "resources/read") {
    return authorizeMessage(context)
  }
  if (
    context.message.method === "ui/message" &&
    (usesCurrentPluginWindow(context) || context.launch.conversationId < 0)
  ) {
    const window = currentPluginWindow(context)
    const authorized = await authorizeMessage({
      ...context,
      message: { ...context.message, method: AUTHORIZE_WINDOW_MESSAGE },
    })
    if (authorized.error || !authorized.accepted) return authorized
    const sent = await sendWindowMessage(context, window)
    notifyPluginAssistantMessage(context.launch.instanceId)
    return sent
  }
  const params = context.message.params as { name?: string } | undefined
  if (
    context.message.method === "tools/call" &&
    params?.name === "iyw_social_suggest"
  ) {
    return suggestWithModel(context, authorizeMessage)
  }
  if (
    context.message.method === "tools/call" &&
    params?.name === "iyw_social_models"
  ) {
    return socialCatalog(context, authorizeMessage)
  }
  if (
    context.message.method === "tools/call" &&
    params?.name === "iyw_social_schedule"
  ) {
    return socialPlan(context, authorizeMessage)
  }
  if (
    context.message.method === "tools/call" &&
    params?.name === "iyw_social_read"
  ) {
    if (!(await confirmSocialRead(context.iframe,context.message.params))) {
      return unsupported("已取消社媒查询", -32000)
    }
    if (getTransport() !== context.transport || !context.iframe.isConnected) {
      return unsupported("插件页面或连接已变化，请重新确认查询", -32000)
    }
  }
  if (
    context.message.method === "tools/call" &&
    params?.name === "infinite_canvas_model_request"
  )
    currentPluginWindow(context)
  if (
    context.message.method === "tools/call" &&
    params?.name === WINDOW_CONTEXT_TOOL
  ) {
    currentPluginWindow(context)
    const authorized = await authorizeMessage(context)
    if (authorized.error || !authorized.accepted) return authorized
    return {
      ...authorized,
      result: windowToolResult(context, authorized.result),
    }
  }
  const authorized = await authorizeMessage(context)
  if (
    context.message.method === "ui/message" &&
    authorized.accepted &&
    !authorized.error
  ) {
    notifyPluginAssistantMessage(context.launch.instanceId)
  }
  if (!authorized.error) resizeFrame(context.iframe, context.message)
  return authorized
}

function authorizeMessage(
  context: MessageContext,
  params: unknown = context.message.params
): ReturnType<typeof pluginAppMessage> {
  const social =
    context.message.method === "tools/call" &&
    [
      "iyw_social_read",
      "iyw_social_suggest",
      "iyw_social_schedule",
      "iyw_social_models",
      "iyw_social_sources",
    ].includes((params as { name?: string } | null)?.name ?? "")
  return context.transport.call(
    "plugin_app_message",
    {
      request: {
        instanceId: context.launch.instanceId,
        leaseToken: context.launch.leaseToken,
        nonce: context.launch.nonce,
        method: context.message.method,
        id: context.message.id,
        params,
      },
    },
    social ? { timeoutMs: SOCIAL_PAGE_TIMEOUT_MS } : undefined
  )
}

const SOCIAL_PAGE_TIMEOUT_MS = 190_000

export function attachBridge(
  bridge: PluginAppBridge,
  iframe: HTMLIFrameElement,
  launch: PluginAppLaunch
) {
  const channel = new MessageChannel()
  iframe.contentWindow?.postMessage(
    { type: "iyw-plugin-app-init", instanceId: launch.instanceId },
    "*",
    [channel.port1]
  )
  bridge.attach(channel.port2)
}
