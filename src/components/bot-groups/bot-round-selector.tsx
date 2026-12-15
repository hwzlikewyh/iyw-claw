"use client"

import { Repeat2 } from "lucide-react"
import { useTranslations } from "next-intl"

const MAX_REPLIES = 64
const MIN_ROUNDS = 2
const MIN_MEMBERS = 2

interface RoundProps {
  count: number
  value?: number
  onChange: (value?: number) => void
  disabled: boolean
}

export function RoundSelector({
  count,
  value,
  onChange,
  disabled,
}: RoundProps) {
  const t = useTranslations("BotGroups")
  const max = count >= MIN_MEMBERS ? Math.floor(MAX_REPLIES / count) : 0
  const last = Math.max(max, value ?? 0)
  const selection = Array.from(
    { length: Math.max(0, last - MIN_ROUNDS + 1) },
    (_, i) => i + MIN_ROUNDS
  )
  return (
    <label
      className="flex min-w-0 items-center gap-1.5"
      title={t("roundMembers")}
    >
      <Repeat2 className="size-3.5 shrink-0" aria-hidden />
      <select
        aria-label={t("discussionRounds")}
        className="max-w-44 truncate bg-background"
        value={value ?? ""}
        disabled={disabled || (!value && max < MIN_ROUNDS)}
        onChange={(event) =>
          onChange(event.target.value ? Number(event.target.value) : undefined)
        }
      >
        <option value="">{t("automaticRounds")}</option>
        {selection.map((round) => (
          <option key={round} value={round} disabled={round > max}>
            {t("roundCount", { count: round })}
          </option>
        ))}
      </select>
      {value && value > max && (
        <span role="alert" className="text-destructive">
          {t(count < MIN_MEMBERS ? "roundMembers" : "roundLimit")}
        </span>
      )}
      {value && value <= max && (
        <span className="tabular-nums">
          {t("plannedReplies", { count: value * count })}
        </span>
      )}
    </label>
  )
}
