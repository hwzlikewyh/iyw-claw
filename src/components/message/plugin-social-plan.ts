import type { pluginAppMessage } from "@/lib/api"
import { getTransport } from "@/lib/transport"
import type { MessageContext } from "./plugin-app-messaging"
import {
  confirmSocialAction,
  labels,
  shortTarget,
  type SocialPrompt,
  type SocialModel,
} from "./plugin-social-confirm"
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
  requestedChannel?: string
  recipe: {
    platform: keyof typeof labels
    action: string
    targets: string[]
    limit: number
    days: number
    minLikes: number
    minComments: number
    exclude: string[]
    comments: number
    sub: boolean
    readCap: number
    concurrency?: number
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
  if (plan.mode === "once") return "仅本次，保留原定时设置"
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

const ESTIMATED_PER_PAGE = 10
const DOUYIN_SEARCH_PAGE = 8
const COMMENTS_PER_PAGE = 20
const ALL_SAMPLE = 200
function estimatedReads(recipe: Plan["recipe"]) {
  const count = recipe.targets.length
  const posts = recipe.action === "post" ? 1 : recipe.limit
  const sample = recipe.comments === allComments ? ALL_SAMPLE : recipe.comments
  const batch =
    recipe.platform === "douyin" && recipe.action === "search"
      ? DOUYIN_SEARCH_PAGE
      : ESTIMATED_PER_PAGE
  const pages = Math.ceil(posts / batch) + Number(recipe.action === "account")
  return count * (pages + posts * Math.ceil(sample / COMMENTS_PER_PAGE))
}

function filterRows(recipe: Plan["recipe"]): [string, string][] {
  if (recipe.action === "post") return []
  const rules = [
    recipe.days && `近 ${recipe.days} 天`,
    recipe.minLikes && `至少 ${recipe.minLikes} 赞`,
    recipe.minComments && `至少 ${recipe.minComments} 条评论`,
  ].filter(Boolean)
  const rows: [string, string][] = []
  if (rules.length) rows.push(["筛选", rules.join(" · ")])
  if (recipe.exclude?.length)
    rows.push(["排除词", recipe.exclude.map(shortTarget).join("、")])
  return rows
}

function scopeRows(plan: Plan, model?: SocialModel): [string, string][] {
  const recipe = plan.recipe
  const { comments, sub, readCap, aiCap } = recipe
  const range =
    recipe.action === "post" ? "仅指定原帖" : `每个对象最多 ${recipe.limit} 帖`
  const perPost =
    comments === allComments
      ? "至末页或每帖 1,200 条"
      : `每帖最多 ${comments} 条主评论`
  const commentText = sub ? perPost + "，含楼中楼共限 1,200 条/帖" : perPost
  return [
    ["采集范围", range],
    ...filterRows(recipe),
    ["评论", comments ? commentText : "不读取"],
    [
      "平台查询",
      `基础约 ${estimatedReads(recipe)} 页${sub ? "，楼中楼另计" : ""} · 上限 ${readCap} 页`,
    ],
    [
      "评论并发",
      comments
        ? `最多 ${recipe.concurrency ?? 1} 路 · 同一串按序读取`
        : "不读取",
    ],
    ["AI 分析", model ? `每次最多 ${aiCap} 次` : "未启用"],
  ]
}

function usageNotice(plan: Plan, model?: SocialModel) {
  if (plan.mode === "remind") return "到点只提醒你确认，不查询平台或调用模型。"
  const { reference, goal, after } = plan.recipe
  const data =
    "原帖" +
    (after.replies ? "、选中评论" : "") +
    (goal || reference ? "和所选业务资料" : "")
  const ai = model ? `通过本地网关将${data}交给模型分析。` : ""
  return ai + "按实际用量计费，达到上限停止。不会向平台发送消息。"
}

function confirmation(
  plan: Plan,
  model?: SocialModel
): SocialPrompt | undefined {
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
  const once = plan.mode === "once"
  const remind = plan.mode === "remind"
  const title = once ? "立即运行一次" : remind ? "启用定时提醒" : "启用自动采集"
  const rows: [string, string][] = [["运行方式", when]]
  if (!remind) rows.push(...scopeRows(plan, model))
  return {
    kind: once ? "run" : "schedule",
    title,
    subtitle: labels[recipe.platform] + " · " + label,
    targets: recipe.targets.map(shortTarget),
    rows,
    model,
    notice: usageNotice(plan, model),
    action: once ? "立即运行" : "保存并启用",
  }
}

async function confirmChange(
  frame: HTMLIFrameElement,
  operation: string,
  settings: Plan
) {
  const id = Number(settings.id)
  if (!Number.isSafeInteger(id) || id <= 0) return false
  const pause = operation === "pause"
  return confirmSocialAction(frame, {
    kind: pause ? "pause" : "remove",
    title: pause ? "暂停定时任务" : "移除定时任务",
    subtitle: `社媒线索 · 定时任务 #${id}`,
    action: pause ? "暂停任务" : "确认移除",
    notice: pause
      ? "后续将不再自动运行。已经发出的请求可能产生费用。"
      : "将从原助理移除这项已暂停的定时任务。",
  })
}

async function prepare(
  context: Frame,
  send: Send,
  args: { operation: string; settings: Plan }
) {
  const { operation, settings } = args
  if (operation === "list") return { operation }
  if (operation === "remove" || operation === "pause")
    return (await confirmChange(context.iframe, operation, settings))
      ? args
      : null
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
  const { requestedModel, requestedChannel, ...rest } = settings
  const model = includesModel(settings)
    ? await resolveSocialModel(context, send, {
        requestedModel,
        requestedChannel,
      })
    : null
  const message = confirmation(settings, model?.display)
  if (!message || !(await confirmSocialAction(context.iframe, message)))
    return null
  model?.verify()
  return {
    operation,
    settings: {
      ...rest,
      model: model?.id ?? "",
      modelChannel: model?.channel ?? "",
    },
  }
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
