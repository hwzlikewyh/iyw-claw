"use client"

import { useLocale, useTranslations } from "next-intl"
import {
  formatLiveUsagePoints,
  formatUsagePoints,
  resolveUsagePoints,
} from "@/lib/usage-points"
import { formatPointDecimal } from "@/lib/point-decimal"
import type { ConfirmedConsumption } from "@/lib/types"
import { formatTurnPoints } from "./turn-usage-format"

export function UsagePointsValue({
  points,
  consumption,
  estimate,
  live = false,
  fixedDecimals = false,
}: {
  points?: string | number | null
  consumption?: ConfirmedConsumption | null
  estimate?: number | null
  live?: boolean
  fixedDecimals?: boolean
}) {
  const locale = useLocale()
  const t = useTranslations("UsagePoints")
  const confirmed = points ?? consumption?.amount
  const partial = !live && consumption?.state === "partial"
  const awaiting = !live && consumption?.state === "pending"
  const value = awaiting
    ? null
    : resolveUsagePoints(confirmed, estimate, consumption?.state)
  if (value == null) return <span className="tabular-nums">{t("pending")}</span>
  const formatted = fixedDecimals
    ? formatTurnPoints(value, locale)
    : live
      ? formatLiveUsagePoints(value, locale)
      : typeof value === "string"
        ? formatPointDecimal(value, locale)
        : formatUsagePoints(value, locale)
  return (
    <span className="tabular-nums" title={String(value)}>
      {t("value", { points: formatted })}
      {partial && (
        <span
          className="ms-1 text-xs font-normal text-muted-foreground"
          title={t("partialHint")}
        >
          {t("pending")}
        </span>
      )}
    </span>
  )
}

export function UsagePointsRow({
  points,
  scope,
  consumption,
  estimate,
  live = false,
}: {
  points?: string | number | null
  scope: "turn" | "session"
  consumption?: ConfirmedConsumption | null
  estimate?: number | null
  live?: boolean
}) {
  const t = useTranslations("UsagePoints")
  return (
    <div className="mt-1 flex items-center justify-between gap-4 border-t border-current/15 pt-1.5 text-xs font-medium">
      <span>{t(scope)}</span>
      <UsagePointsValue
        points={points}
        consumption={consumption}
        estimate={estimate}
        live={live}
      />
    </div>
  )
}
