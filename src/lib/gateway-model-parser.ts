export interface GatewayModel {
  id: string
  name: string
  description: string | null
  iconUrl?: string | null
  displayGroup?: string
  priceMultiplier?: number | null
  efforts: string[]
  defaultEffort: string | null
  fastModeSupported: boolean
  fastModeDefaultEnabled: boolean
  capabilities: GatewayModelCapabilities
  imageInputMode: GatewayImageInputMode
  contextWindow: number | null
  defaultContextWindow?: number | null
  contextWindowTiers?: number[]
  compactionThresholdPercents?: number[]
  maxInputTokens: number | null
  maxOutputTokens: number | null
  compactionAtTokens: number | null
  tokenPrice?: GatewayTokenPrice | null
}

export interface GatewayTokenPrice {
  currency: string
  unit: string
  input: number
  output: number
  cached_input: number
  cache_creation: number
  points_per_cny: string | null
  reasoning_output: number
  cache_creation_5m: number
  cache_creation_1h: number
  image_billing_mode: string
}

export interface GatewayModelCapabilities {
  streaming: boolean
  toolCalling: boolean
  parallelToolCalling: boolean
  webSearch: boolean
  vision: boolean
  audioInput: boolean
  structuredOutput: boolean
  promptCache: boolean
  imageGeneration: boolean
  imageEditing: boolean
  videoGeneration: boolean
}

export type GatewayImageInputMode = "native" | "fallback" | "none"

function uniqueStrings(value: unknown): string[] {
  if (!Array.isArray(value)) return []
  return Array.from(
    new Set(
      value.flatMap((item) => {
        if (typeof item !== "string") return []
        const trimmed = item.trim()
        return trimmed ? [trimmed] : []
      })
    )
  )
}

function booleanField(value: Record<string, unknown>, key: string): boolean {
  return value[key] === true
}

function tokenLimit(
  value: Record<string, unknown>,
  key: string
): number | null {
  const limit = value[key]
  return typeof limit === "number" && Number.isSafeInteger(limit) && limit >= 0
    ? limit
    : null
}

function parseCapabilities(value: unknown): GatewayModelCapabilities {
  const raw = value && typeof value === "object" ? value : {}
  const capabilities = raw as Record<string, unknown>
  return {
    streaming: booleanField(capabilities, "streaming"),
    toolCalling: booleanField(capabilities, "tool_calling"),
    parallelToolCalling: booleanField(capabilities, "parallel_tool_calling"),
    webSearch: booleanField(capabilities, "web_search"),
    vision: booleanField(capabilities, "vision"),
    audioInput: booleanField(capabilities, "audio_input"),
    structuredOutput: booleanField(capabilities, "structured_output"),
    promptCache: booleanField(capabilities, "prompt_cache"),
    imageGeneration: booleanField(capabilities, "image_generation"),
    imageEditing: booleanField(capabilities, "image_editing"),
    videoGeneration: booleanField(capabilities, "video_generation"),
  }
}

function parseImageInputMode(
  value: unknown,
  capabilities: GatewayModelCapabilities
): GatewayImageInputMode {
  const raw = value && typeof value === "object" ? value : {}
  const mode = (raw as Record<string, unknown>).mode
  if (mode === "native" || mode === "fallback" || mode === "none") {
    return mode
  }
  return capabilities.vision ? "native" : "none"
}

function optionalPriceNumber(
  raw: Record<string, unknown>,
  key: string
): number | null {
  const field = raw[key]
  return field === undefined
    ? 0
    : typeof field === "number" && Number.isFinite(field)
      ? field
      : null
}

function parseOptionalTokenPriceFields(
  raw: Record<string, unknown>
): Pick<
  GatewayTokenPrice,
  | "points_per_cny"
  | "reasoning_output"
  | "cache_creation_5m"
  | "cache_creation_1h"
  | "image_billing_mode"
> | null {
  const pointsPerCny = raw.points_per_cny
  const reasoningOutput = optionalPriceNumber(raw, "reasoning_output")
  const cacheCreation5m = optionalPriceNumber(raw, "cache_creation_5m")
  const cacheCreation1h = optionalPriceNumber(raw, "cache_creation_1h")
  const imageBillingMode = raw.image_billing_mode
  if (
    (pointsPerCny != null && typeof pointsPerCny !== "string") ||
    reasoningOutput === null ||
    cacheCreation5m === null ||
    cacheCreation1h === null ||
    (imageBillingMode !== undefined && typeof imageBillingMode !== "string")
  )
    return null
  return {
    points_per_cny: pointsPerCny ?? null,
    reasoning_output: reasoningOutput,
    cache_creation_5m: cacheCreation5m,
    cache_creation_1h: cacheCreation1h,
    image_billing_mode:
      typeof imageBillingMode === "string" ? imageBillingMode : "",
  }
}

function parseTokenPrice(value: unknown): GatewayTokenPrice | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) return null
  const raw = value as Record<string, unknown>
  const required = ["input", "output", "cached_input", "cache_creation"]
  if (
    required.some(
      (key) => typeof raw[key] !== "number" || !Number.isFinite(raw[key])
    ) ||
    typeof raw.currency !== "string" ||
    typeof raw.unit !== "string"
  )
    return null
  const optional = parseOptionalTokenPriceFields(raw)
  if (!optional) return null
  return {
    currency: raw.currency,
    unit: raw.unit,
    input: raw.input as number,
    output: raw.output as number,
    cached_input: raw.cached_input as number,
    cache_creation: raw.cache_creation as number,
    ...optional,
  }
}

function sameTokenPrice(left: GatewayTokenPrice, right: GatewayTokenPrice) {
  return Object.keys(left).every(
    (key) =>
      left[key as keyof GatewayTokenPrice] ===
      right[key as keyof GatewayTokenPrice]
  )
}

function parseTokenPrices(value: unknown): GatewayTokenPrice | null {
  if (!Array.isArray(value) || value.length === 0) return null
  const prices = value.map(parseTokenPrice)
  const first = prices[0]
  return first && prices.every((price) => price && sameTokenPrice(first, price))
    ? first
    : null
}

function parseGatewayModel(value: unknown): GatewayModel | null {
  if (!value || typeof value !== "object") return null
  const raw = value as Record<string, unknown>
  const id = typeof raw.id === "string" ? raw.id.trim() : ""
  if (!id) return null
  const reasoning =
    raw.reasoning && typeof raw.reasoning === "object"
      ? (raw.reasoning as Record<string, unknown>)
      : {}
  const efforts = uniqueStrings(reasoning.efforts)
  const defaultEffort =
    typeof reasoning.default_effort === "string" &&
    reasoning.default_effort.trim()
      ? reasoning.default_effort.trim()
      : null
  const fastMode =
    raw.fast_mode && typeof raw.fast_mode === "object"
      ? (raw.fast_mode as Record<string, unknown>)
      : {}
  const capabilities = parseCapabilities(raw.capabilities)
  const tokenPrice = parseTokenPrices(raw.prices)
  const iconUrl =
    typeof raw.icon_url === "string" && raw.icon_url.trim()
      ? raw.icon_url.trim()
      : undefined
  const limits =
    raw.limits && typeof raw.limits === "object"
      ? (raw.limits as Record<string, unknown>)
      : {}
  return {
    id,
    name:
      typeof raw.display_name === "string" && raw.display_name.trim()
        ? raw.display_name.trim()
        : id,
    description:
      typeof raw.description === "string" && raw.description.trim()
        ? raw.description.trim()
        : null,
    ...(iconUrl ? { iconUrl } : {}),
    ...(typeof raw.display_group === "string"
      ? { displayGroup: raw.display_group.trim() }
      : {}),
    priceMultiplier:
      typeof raw.price_multiplier === "number" &&
      Number.isFinite(raw.price_multiplier) &&
      raw.price_multiplier >= 0
        ? raw.price_multiplier
        : null,
    efforts,
    defaultEffort,
    fastModeSupported: fastMode.supported === true,
    fastModeDefaultEnabled: fastMode.default_enabled === true,
    capabilities,
    imageInputMode: parseImageInputMode(raw.image_input, capabilities),
    contextWindow: tokenLimit(limits, "context_window"),
    defaultContextWindow: tokenLimit(limits, "default_context_window"),
    contextWindowTiers: Array.isArray(limits.context_window_tiers)
      ? limits.context_window_tiers.filter(
          (tokens): tokens is number =>
            typeof tokens === "number" &&
            Number.isSafeInteger(tokens) &&
            tokens > 0
        )
      : [],
    maxInputTokens: tokenLimit(limits, "max_input_tokens"),
    compactionThresholdPercents: Array.isArray(
      limits.compaction_threshold_percents
    )
      ? limits.compaction_threshold_percents.filter(
          (percent): percent is number =>
            typeof percent === "number" &&
            Number.isInteger(percent) &&
            percent >= 1 &&
            percent <= 100
        )
      : [],
    maxOutputTokens: tokenLimit(limits, "max_output_tokens"),
    compactionAtTokens: tokenLimit(limits, "compaction_at_tokens"),
    ...(Object.prototype.hasOwnProperty.call(raw, "prices")
      ? { tokenPrice }
      : {}),
  }
}

export function parseGatewayModels(payload: unknown): GatewayModel[] {
  if (!payload || typeof payload !== "object") return []
  const data = (payload as { data?: unknown }).data
  if (!Array.isArray(data)) return []
  const seen = new Set<string>()
  return data.flatMap((item) => {
    const model = parseGatewayModel(item)
    if (!model || seen.has(model.id)) return []
    seen.add(model.id)
    return [model]
  })
}

/**
 * 模型目录响应里随 `data` 一起下发的账号路由数据（`route_groups` / `channel_options`）。
 * 字段缺失或结构不符时返回 null，表示这份目录不带路由数据。
 */
export interface GatewayRoutePayload {
  routeGroups: unknown
  channelOptions: unknown
}

export function parseGatewayRoutePayload(
  payload: unknown
): GatewayRoutePayload | null {
  if (!payload || typeof payload !== "object") return null
  const raw = payload as Record<string, unknown>
  const routeGroups = raw.route_groups
  const channelOptions = raw.channel_options
  if (!Array.isArray(routeGroups)) return null
  if (!channelOptions || typeof channelOptions !== "object") return null
  return { routeGroups, channelOptions }
}
