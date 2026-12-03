const MAX_ERROR_LENGTH = 16_384
const MAX_ERROR_DEPTH = 6

export const FUSION_POINT_ERROR_KINDS = {
  insufficient_points: "insufficientBalance",
  points_quota_exceeded: "quotaExceeded",
  points_balance_unavailable: "pointsBalanceUnavailable",
} as const

export type FusionPointErrorCode = keyof typeof FUSION_POINT_ERROR_KINDS

function knownCode(value: unknown): FusionPointErrorCode | null {
  return typeof value === "string" &&
    Object.prototype.hasOwnProperty.call(FUSION_POINT_ERROR_KINDS, value)
    ? (value as FusionPointErrorCode)
    : null
}

/** 优先读取结构化业务码；只对明确的错误包装兼容旧 SDK 文本。 */
export function fusionPointErrorCode(
  value: unknown,
  depth = 0
): FusionPointErrorCode | null {
  if (depth >= MAX_ERROR_DEPTH) return null
  if (typeof value === "string") return parseErrorText(value, depth)
  if (!value || typeof value !== "object" || Array.isArray(value)) return null
  const error = value as Record<string, unknown>
  const direct = knownCode(error.code) ?? knownCode(error.error_code)
  if (direct) return direct
  for (const key of [
    "error",
    "error_details",
    "data",
    "error_info",
    "responseBody",
    "body",
    "details",
    "message",
  ]) {
    const code = fusionPointErrorCode(error[key], depth + 1)
    if (code) return code
  }
  return null
}

function parseErrorText(
  text: string,
  depth: number
): FusionPointErrorCode | null {
  if (text.length > MAX_ERROR_LENGTH) return null
  const value = text.trim()
  const direct = knownCode(value)
  if (direct) return direct
  try {
    return fusionPointErrorCode(JSON.parse(value), depth + 1)
  } catch {
    // 非 JSON 的诊断包装继续兼容；普通回复正文不按业务错误重写。
  }
  if (
    !/^(?:internal error|acp protocol error|api(?:status)? error|error\b|http\b|unexpected status|request\b|connection failed|iyw image request failed|mcp error|tool call error|event:|data:)/i.test(
      value
    )
  ) {
    return null
  }
  const first = value.indexOf("{")
  const last = value.lastIndexOf("}")
  if (first >= 0 && last > first) {
    try {
      const code = fusionPointErrorCode(
        JSON.parse(value.slice(first, last + 1)),
        depth + 1
      )
      if (code) return code
    } catch {
      // 部分 SDK 会把 JSON 再转义或截断，保留白名单错误码兜底。
    }
  }
  return knownCode(
    value.match(
      /\b(insufficient_points|points_quota_exceeded|points_balance_unavailable)\b/
    )?.[1]
  )
}
