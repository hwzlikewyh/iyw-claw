import type { pluginAppMessage } from "@/lib/api"
import { getTransport } from "@/lib/transport"
import type { MessageContext } from "./plugin-app-messaging"
import { confirmSocialAction, labels } from "./plugin-social-confirm"
import { resolveSocialModel } from "./plugin-social-models"
import { unsupported } from "./plugin-app-protocol"

type Plan = {
  id?: number
  task: string
  mode: "remind" | "collect" | "once"
  days: string
  times: string[]
  every: number
  timezone: string
  requestedModel?: string
  recipe: {
    platform: keyof typeof labels
    action: string
    targets: string[]
    limit: number
    comments: number
    sub: boolean
    readCap: number
    aiCap: number
    goal: string
    reference: string
    after: { match: boolean; replies: boolean }
  }
}
type Frame = MessageContext & { iframe: HTMLIFrameElement }
type Send = (
  context: MessageContext,
  params: unknown
) => ReturnType<typeof pluginAppMessage>
const cadence = new Map([
  ["daily", "每天"],
  ["weekdays", "周一至周五"],
  ["monday", "每周一"],
])
const modes = new Map([
  ["search", "关键词"],
  ["index", "指数选题"],
  ["account", "跟踪账号"],
  ["post", "指定帖子"],
])
const cancel = () => unsupported("已取消采集操作", -32000)
const maxTimes = 12
const maxTargets = 10
const allComments = 1200

function frequency(plan: Plan) {
  if (plan.mode === "once") return "手动运行一次，不改变定时设置"
  if (plan.timezone !== Intl.DateTimeFormat().resolvedOptions().timeZone) return
  if (plan.days === "interval" && [1, 2, 3, 4, 6, 8, 12].includes(plan.every))
    return `从 00:00 起每 ${plan.every} 小时 · ${plan.timezone}`
  const label = cadence.get(plan.days)
  const valid = plan.times?.every((time) =>
    /^(?:[01]\d|2[0-3]):[0-5]\d$/.test(time)
  )
  if (!label || !valid || !plan.times.length || plan.times.length > maxTimes)
    return
  return `${label} ${plan.times.join("、")} · ${plan.timezone}`
}

function describe(plan: Plan, model?: string) {
  const { comments, sub, readCap, aiCap, goal, reference } = plan.recipe
  if (plan.mode === "remind")
    return "仅标记待确认，到点不查询平台、不调用模型。"
  const top =
    comments === allComments
      ? "读取至末页或容量上限"
      : `每帖最多 ${comments} 条`
  const extra = sub
    ? "，另取楼中楼，合计每帖最多 1,200 条"
    : "，每帖容量 1,200 条"
  const scope = comments ? `主评论${top}${extra}` : "不读取评论"
  const advice = model
    ? `${model} · 每次最多分析 ${aiCap} 次。将提交本次采集的原帖、选中评论${goal || reference ? "及你选择的业务资料" : ""}。`
    : "不调用模型。"
  return `${scope}，每次最多查询 ${readCap} 页。\n${advice}\n可能消耗账号额度。不会向社交平台发送消息。`
}

function shortTarget(value: string) {
  const text = value.replace(/[\p{Cc}\p{Cf}]/gu, " ")
  return text.startsWith("https://")
    ? text.split(/[?#]/)[0].slice(0, 100)
    : text.slice(0, 100)
}

function confirmation(plan: Plan, model?: string) {
  const recipe = plan.recipe
  const label = modes.get(recipe.action)
  const when = frequency(plan)
  if (
    !Object.prototype.hasOwnProperty.call(labels, recipe.platform) ||
    !label ||
    !when
  )
    return
  if (!recipe.targets.length || recipe.targets.length > maxTargets) return
  const title =
    plan.mode === "once" ? "确认立即运行？" : "确认保存并启用定时任务？"
  const limit =
    recipe.action === "post" ? "" : ` · 每个对象最多 ${recipe.limit} 帖`
  const targets = recipe.targets.map(shortTarget).join("、")
  return `${title}\n${labels[recipe.platform]} · ${label}${limit}\n${targets}\n${when}\n\n${describe(plan, model)}`
}

async function confirmChange(operation: string, settings: Plan) {
  const id = Number(settings.id)
  if (!Number.isSafeInteger(id) || id <= 0) return false
  if (operation === "pause")
    return confirmSocialAction(
      `暂停定时任务 #${id}？已发出的请求可能产生费用。`
    )
  return confirmSocialAction(`从原助理移除已暂停的定时任务 #${id}？`)
}

async function prepare(
  context: Frame,
  send: Send,
  args: { operation: string; settings: Plan }
) {
  const { operation, settings } = args
  if (operation === "list") return { operation }
  if (operation === "remove" || operation === "pause")
    return (await confirmChange(operation, settings)) ? args : null
  if (!["save", "run"].includes(operation)) return null
  if ((operation === "run") !== (settings.mode === "once")) return null
  return authorizePlan({ context, send }, operation, settings)
}

function includesModel(plan: Plan) {
  const { after } = plan.recipe
  return plan.mode !== "remind" && (after.match || after.replies)
}

async function authorizePlan(
  { context, send }: { context: Frame; send: Send },
  operation: string,
  settings: Plan
) {
  const { requestedModel, ...rest } = settings
  const model = includesModel(settings)
    ? await resolveSocialModel(context, send, requestedModel)
    : null
  const message = confirmation(settings, model?.name)
  if (!message || !(await confirmSocialAction(message))) return null
  model?.verify()
  return { operation, settings: { ...rest, model: model?.id ?? "" } }
}

export async function socialPlan(context: Frame, send: Send) {
  const params = context.message.params as {
    arguments: { operation: string; settings: Plan }
  }
  const args = await prepare(context, send, params.arguments)
  if (!args) return cancel()
  if (getTransport() !== context.transport || !context.iframe.isConnected)
    return unsupported("插件连接已变化，请重新确认", -32000)
  return send(context, { name: "iyw_social_schedule", arguments: args })
}
