import type { pluginAppMessage } from "@/lib/api"
import type { MessageContext } from "./plugin-app-messaging"
import { readPluginWindowContext } from "@/lib/plugin-window-context"
import { getTransport } from "@/lib/transport"
import { currentPluginWindow } from "./plugin-app-window"
import { confirmSocialAction } from "./plugin-social-confirm"
import { displayChoice, type Choice } from "./plugin-social-icons"
import { unsupported } from "./plugin-app-protocol"

type PluginContext = MessageContext & { iframe: HTMLIFrameElement }
type Send = (
  context: MessageContext,
  params: unknown
) => ReturnType<typeof pluginAppMessage>

export async function socialCatalog(context: PluginContext, send: Send) {
  const result = await send(context, {
    name: "iyw_social_models",
    arguments: {},
  })
  if (!result.accepted || result.error) return result
  const data = result.result as { structuredContent: { options: Choice[] } }
  if (getTransport() !== context.transport || !context.iframe.isConnected)
    throw Error("插件连接已变化，请重新打开插件")
  const current =
    readPluginWindowContext(context.launch.conversationId)?.modelId ?? ""
  const options = await Promise.all(
    data.structuredContent.options.map(displayChoice)
  )
  if (getTransport() !== context.transport || !context.iframe.isConnected)
    throw Error("插件连接已变化，请重新打开插件")
  return {
    ...result,
    result: { content: [], structuredContent: { options, current } },
  }
}

function hasModelId(id: unknown): id is string {
  return typeof id === "string" && id.length > 0
}

export async function resolveSocialModel(
  context: PluginContext,
  send: Send,
  requested: unknown
) {
  const active = requested ? null : currentPluginWindow(context)
  const id = requested || active?.modelId
  if (!hasModelId(id)) throw Error("请在插件或原会话中选择模型或路由组")
  const result = await socialCatalog(context, send)
  if (result.error || !result.accepted)
    throw Error(result.error?.message || "模型目录尚未就绪")
  const data = result.result as { structuredContent: { options: Choice[] } }
  const choice = data.structuredContent.options.find(
    (entry) => entry.value === id
  )
  if (!choice)
    throw Error("所选模型或路由组不可用，请在插件的模型设置中刷新并重选")
  return {
    id,
    display: choice,
    verify() {
      if (getTransport() !== context.transport || !context.iframe.isConnected)
        throw Error("插件连接已变化，请重新确认")
      if (!active) return
      const next = currentPluginWindow(context)
      if (
        active.tabId !== next.tabId ||
        active.windowId !== next.windowId ||
        active.modelId !== next.modelId
      )
        throw Error("原会话或模型已变化，请重新确认")
    },
  }
}

export async function suggestWithModel(context: PluginContext, send: Send) {
  const params = context.message.params as {
    arguments: Record<string, unknown>
  }
  const { requestedModel, ...material } = params.arguments
  const model = await resolveSocialModel(context, send, requestedModel)
  const confirmed = await confirmSocialAction(context.iframe, {
    kind: "analyze",
    title: "生成回复建议",
    subtitle: "社媒线索 · 本地模型网关",
    model: model.display,
    rows: [
      [
        "提交内容",
        [
          "原帖",
          material.comment && "选中评论",
          (material.goal || material.reference) && "所选业务资料",
        ]
          .filter(Boolean)
          .join("、"),
      ],
    ],
    notice:
      "本次分析可能消耗模型额度。生成的建议只返回插件，由你选择是否采用。",
    action: "生成建议",
  })
  if (!confirmed) return unsupported("已取消 AI 分析", -32000)
  model.verify()
  return send(context, {
    name: "iyw_social_suggest",
    arguments: { ...material, model: model.id },
  })
}
