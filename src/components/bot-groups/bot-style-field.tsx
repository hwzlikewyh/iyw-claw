"use client"

import { useState } from "react"
import { useTranslations } from "next-intl"
import { Label } from "@/components/ui/label"

const BOT_STYLE = "\n\n[Bot preferences]\n"
export const PERSONA_LIMIT = 4000

function splitStyle(value: string) {
  const index = value.lastIndexOf(BOT_STYLE.trimStart())
  if (index < 0 || (index > 0 && !value.slice(0, index).endsWith("\n\n")))
    return [value, ""]
  return [
    value.slice(0, index).trimEnd(),
    value.slice(index + BOT_STYLE.trimStart().length),
  ]
}

export function useBotStyle(initial: string) {
  const [initialRole, initialStyle] = splitStyle(initial)
  const [role, setRole] = useState(initialRole)
  const [style, setStyle] = useState(initialStyle)
  const persona = style.trim()
    ? role.trimEnd() + BOT_STYLE + style.trim()
    : role
  const tooLong = Array.from(persona).length > PERSONA_LIMIT
  return { role, setRole, style, setStyle, persona, tooLong }
}

export function BotStyleField({
  style,
  setStyle,
  tooLong,
}: {
  style: string
  setStyle: (value: string) => void
  tooLong: boolean
}) {
  const t = useTranslations("BotGroups")
  return (
    <div className="grid gap-2">
      <Label htmlFor="bot-style">{t("memory.style")}</Label>
      <textarea
        id="bot-style"
        rows={2}
        maxLength={PERSONA_LIMIT}
        value={style}
        className="w-full resize-y rounded-md border bg-background px-3 py-2 text-sm"
        aria-invalid={tooLong}
        aria-describedby="bot-style-info"
        onChange={(event) => setStyle(event.target.value)}
      />
      <p id="bot-style-info" className="text-xs text-muted-foreground">
        {t("memory.scope")}
      </p>
      {tooLong && (
        <p role="alert" className="text-xs text-destructive">
          {t("memory.long")}
        </p>
      )}
    </div>
  )
}
