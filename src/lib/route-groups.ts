/**
 * 用户级路由组与渠道选择的纯逻辑：解析 Fusion 返回、计算倍率区间与健康状态。
 * 网络请求在 `api.ts`，这里不依赖 transport，便于单独测试。
 */

export type RouteHealthStatus = "ok" | "warn" | "bad" | "off"

export interface RouteChannelOption {
  id: string
  name: string
  provider: string
  status: RouteHealthStatus
  latencyMs: number | null
  successRate: number | null
  multiplier: number | null
}

export interface ChannelOptionModel {
  model: string
  name: string
  defaultMultiplier: number | null
  channels: RouteChannelOption[]
}

export interface RouteGroupMember {
  model: string
  channel: string
  weight?: number
  off?: boolean
  invalid?: boolean
}

export interface RouteGroup {
  id: string
  name: string
  note: string | null
  enabled: boolean
  isDefault: boolean
  routing: string
  members: RouteGroupMember[]
  ruleCount: number
  affinity: string | null
}

export interface RouteSelection {
  routeGroup: string | null
  channel: string | null
}

export const ROUTE_GROUPS_EDIT_URL = "https://ai.iyw.cn/#/route-groups"
const SELECTION_STORAGE_KEY = "iyw-claw.route-selection.v1"
const EMPTY_SELECTION: RouteSelection = { routeGroup: null, channel: null }

type RawRecord = Record<string, unknown>

function record(value: unknown): RawRecord | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as RawRecord)
    : null
}

function unwrapEnvelope(raw: unknown): unknown {
  const envelope = record(raw)
  if (!envelope) return raw
  // 兼容 {code:1,data} 信封与直接返回的负载。
  return envelope.data ?? envelope
}

function text(value: unknown): string | null {
  if (typeof value !== "string") return null
  const trimmed = value.trim()
  return trimmed ? trimmed : null
}

function idText(value: unknown): string | null {
  if (typeof value === "string") return text(value)
  if (typeof value === "number" && Number.isFinite(value)) return String(value)
  return null
}

function finiteNumber(value: unknown): number | null {
  if (typeof value === "number" && Number.isFinite(value)) return value
  if (typeof value === "string" && value.trim()) {
    const parsed = Number(value)
    if (Number.isFinite(parsed)) return parsed
  }
  return null
}

function healthStatus(value: unknown): RouteHealthStatus {
  const normalized = text(value)?.toLowerCase()
  if (normalized === "ok" || normalized === "healthy") return "ok"
  if (
    normalized === "warn" ||
    normalized === "warning" ||
    normalized === "slow"
  ) {
    return "warn"
  }
  if (
    normalized === "bad" ||
    normalized === "down" ||
    normalized === "unhealthy"
  ) {
    return "bad"
  }
  return "off"
}

function parseChannel(raw: unknown): RouteChannelOption | null {
  const item = record(raw)
  if (!item) return null
  const id = idText(item.id ?? item.channel_id ?? item.channelId)
  if (!id) return null
  return {
    id,
    name: text(item.name) ?? text(item.channel_name) ?? id,
    provider: text(item.provider) ?? "",
    status: healthStatus(item.status ?? item.health),
    latencyMs: finiteNumber(item.latency_ms ?? item.latencyMs ?? item.latency),
    successRate: finiteNumber(item.success_rate ?? item.successRate),
    multiplier: finiteNumber(item.multiplier ?? item.mult),
  }
}

export function parseChannelOptions(raw: unknown): ChannelOptionModel[] {
  const payload = record(unwrapEnvelope(raw))
  const list = payload?.models
  if (!Array.isArray(list)) return []
  const models: ChannelOptionModel[] = []
  for (const entry of list) {
    const item = record(entry)
    if (!item) continue
    const model = text(item.model ?? item.id)
    if (!model) continue
    const channels = Array.isArray(item.channels)
      ? item.channels
          .map(parseChannel)
          .filter((channel): channel is RouteChannelOption => channel !== null)
      : []
    models.push({
      model,
      name: text(item.name) ?? model,
      defaultMultiplier: finiteNumber(
        item.default_multiplier ??
          item.defaultMultiplier ??
          item.price_multiplier
      ),
      channels,
    })
  }
  return models
}

function parseMember(raw: unknown): RouteGroupMember | null {
  const item = record(raw)
  if (!item) return null
  const model = text(item.model)
  const channel = idText(item.channel ?? item.channel_id ?? item.channelId)
  if (!model || !channel) return null
  return {
    model,
    channel,
    weight: finiteNumber(item.weight) ?? undefined,
    off: item.off === true,
    invalid: item.invalid === true,
  }
}

function parseGroup(raw: unknown): RouteGroup | null {
  const item = record(raw)
  if (!item) return null
  const id = idText(item.id ?? item.group_id ?? item.groupId)
  if (!id) return null
  const members = Array.isArray(item.members)
    ? item.members
        .map(parseMember)
        .filter((member): member is RouteGroupMember => member !== null)
    : []
  return {
    id,
    name: text(item.name) ?? id,
    note: text(item.note ?? item.description),
    enabled: item.enabled !== false,
    isDefault: item.is_default === true || item.isDefault === true,
    routing: text(item.routing) ?? "fast",
    members,
    ruleCount: Array.isArray(item.rules) ? item.rules.length : 0,
    affinity: text(item.affinity),
  }
}

export function parseRouteGroups(raw: unknown): RouteGroup[] {
  const payload = unwrapEnvelope(raw)
  const unwrapped = record(payload)
  const list = Array.isArray(payload)
    ? payload
    : (unwrapped?.groups ?? unwrapped?.items ?? unwrapped?.list)
  if (!Array.isArray(list)) return []
  return list
    .map(parseGroup)
    .filter((group): group is RouteGroup => group !== null)
}

function normalizeId(value: unknown): string | null {
  return text(value)
}

export function normalizeRouteSelection(input: unknown): RouteSelection {
  const item = record(input) ?? {}
  const routeGroup = normalizeId(item.routeGroup ?? item.route_group)
  const channel = routeGroup ? null : normalizeId(item.channel)
  return { routeGroup, channel }
}

export function readRouteSelection(): RouteSelection {
  if (typeof window === "undefined") return { ...EMPTY_SELECTION }
  try {
    const raw = localStorage.getItem(SELECTION_STORAGE_KEY)
    return raw
      ? normalizeRouteSelection(JSON.parse(raw))
      : { ...EMPTY_SELECTION }
  } catch {
    return { ...EMPTY_SELECTION }
  }
}

export function writeRouteSelection(input: unknown): RouteSelection {
  const next = normalizeRouteSelection(input)
  if (typeof window !== "undefined") {
    try {
      localStorage.setItem(SELECTION_STORAGE_KEY, JSON.stringify(next))
    } catch {
      /* ignore */
    }
  }
  return next
}

export function isSameSelection(
  left: RouteSelection,
  right: RouteSelection
): boolean {
  return left.routeGroup === right.routeGroup && left.channel === right.channel
}

/** 路由组中启用的成员渠道（排除被关闭或已失效的成员）。 */
export function activeGroupChannels(
  group: RouteGroup,
  options: ChannelOptionModel[]
): RouteChannelOption[] {
  const channels = new Map<string, RouteChannelOption>()
  for (const model of options) {
    for (const channel of model.channels) channels.set(channel.id, channel)
  }
  const seen = new Set<string>()
  const active: RouteChannelOption[] = []
  for (const member of group.members) {
    if (member.off || member.invalid) continue
    const channel = channels.get(member.channel)
    if (!channel || seen.has(channel.id)) continue
    seen.add(channel.id)
    active.push(channel)
  }
  return active
}

export function groupMultiplierRange(
  group: RouteGroup,
  options: ChannelOptionModel[]
): { min: number; max: number } | null {
  const values = activeGroupChannels(group, options)
    .map((channel) => channel.multiplier)
    .filter((value): value is number => value != null && value >= 0)
  if (values.length === 0) return null
  return { min: Math.min(...values), max: Math.max(...values) }
}

export function groupHealth(
  group: RouteGroup,
  options: ChannelOptionModel[]
): RouteHealthStatus {
  const active = activeGroupChannels(group, options)
  if (active.length === 0) return "off"
  if (active.some((channel) => channel.status === "ok")) return "ok"
  if (active.some((channel) => channel.status === "warn")) return "warn"
  return "bad"
}

export function groupActiveMemberCount(group: RouteGroup): number {
  return group.members.filter((member) => !member.off && !member.invalid).length
}

/**
 * 路由组里启用成员覆盖的模型（去重，保持成员顺序）。
 * Fusion 只对「请求模型命中成员模型」的请求应用路由组，模型选择器据此提示或切换模型。
 */
export function groupMemberModels(group: RouteGroup): string[] {
  const models: string[] = []
  for (const member of group.members) {
    if (member.off || member.invalid) continue
    if (!models.includes(member.model)) models.push(member.model)
  }
  return models
}

/** 该路由组是否覆盖某个模型；不覆盖时请求会走后端默认路由。 */
export function groupCoversModel(group: RouteGroup, model: string): boolean {
  return groupMemberModels(group).includes(model)
}

/** 模型开放渠道的整体健康：有 ok 就 ok，否则 warn / bad / off。 */
export function modelHealth(
  model: string,
  options: ChannelOptionModel[]
): RouteHealthStatus {
  const channels = channelOptionsForModel(model, options)?.channels ?? []
  if (channels.length === 0) return "off"
  if (channels.some((channel) => channel.status === "ok")) return "ok"
  if (channels.some((channel) => channel.status === "warn")) return "warn"
  return "bad"
}

export function channelOptionsForModel(
  model: string,
  options: ChannelOptionModel[]
): ChannelOptionModel | null {
  return options.find((item) => item.model === model) ?? null
}

export function selectedChannelOption(
  model: string,
  options: ChannelOptionModel[],
  selection: RouteSelection
): RouteChannelOption | null {
  if (selection.routeGroup || !selection.channel) return null
  const entry = channelOptionsForModel(model, options)
  return (
    entry?.channels.find((channel) => channel.id === selection.channel) ?? null
  )
}

/** 模型列表行展示的倍率：选了渠道就用该渠道倍率，否则用模型默认倍率。 */
export function effectiveMultiplier(
  model: string,
  options: ChannelOptionModel[],
  selection: RouteSelection
): number | null {
  if (selection.routeGroup) return null
  const channel = selectedChannelOption(model, options, selection)
  if (channel?.multiplier != null) return channel.multiplier
  return channelOptionsForModel(model, options)?.defaultMultiplier ?? null
}

/** 倍率展示与原型一致：固定 6 位小数，如 0.128333x。 */
export function formatMultiplier(value: number): string {
  return `${value.toFixed(6)}x`
}

export function formatMultiplierRange(range: {
  min: number
  max: number
}): string {
  return range.min === range.max
    ? formatMultiplier(range.min)
    : `${formatMultiplier(range.min)} ~ ${formatMultiplier(range.max)}`
}
