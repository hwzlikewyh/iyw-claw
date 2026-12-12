import { formatPointDecimal } from "@/lib/point-decimal"
import { formatUsagePoints } from "@/lib/usage-points"

// 只格式化展示，不把后端消费记录转为浮点数或重新计算扣费。
export function formatTurnPoints(
  value: string | number,
  locale: string
): string {
  return typeof value === "string"
    ? formatPointDecimal(value, locale, true)
    : formatUsagePoints(value, locale, true)
}
