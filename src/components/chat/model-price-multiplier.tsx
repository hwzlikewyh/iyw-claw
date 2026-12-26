"use client"

import { cn } from "@/lib/utils"

const MIN_DECIMAL_MULTIPLIER = 0.000001
const LARGE_MULTIPLIER = 1000
const multiplierFormatter = new Intl.NumberFormat("en-US", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 6,
  useGrouping: false,
})

export function ModelPriceMultiplier({
  value,
  className,
  decimals,
}: {
  value?: number | null
  className?: string
  /** 固定小数位（模型选择器按原型固定 6 位）；不传时沿用 2~6 位的默认格式。 */
  decimals?: number
}) {
  if (value == null || !Number.isFinite(value) || value < 0) return null

  const extreme =
    (value > 0 && value < MIN_DECIMAL_MULTIPLIER) || value >= LARGE_MULTIPLIER
  const formatted = extreme
    ? value.toExponential(2)
    : decimals != null
      ? value.toFixed(decimals)
      : multiplierFormatter.format(value)
  const label = `${formatted}x`

  return (
    <span
      className={cn(
        "inline-flex w-20 shrink-0 justify-end text-xs text-muted-foreground tabular-nums whitespace-nowrap",
        className
      )}
      title={`${value}x`}
      aria-label={label}
    >
      {label}
    </span>
  )
}
