import { useEffect, useState } from "react"
import { useTranslations } from "next-intl"
import {
  getCachedGatewayModels,
  getGatewayModels,
} from "@/lib/gateway-model-catalog"
import type { AgentType } from "@/lib/types"

export function BotModel({
  agent,
  value,
  onChange,
}: {
  agent: AgentType
  value: string
  onChange: (id: string) => void
}) {
  const t = useTranslations("BotGroups")
  const [models, setModels] = useState(() => getCachedGatewayModels(agent))
  const [failed, setFailed] = useState(false)
  const [attempt, retry] = useState(0)
  useEffect(() => {
    let active = true
    void getGatewayModels(agent).then(
      (items) => {
        if (active) {
          setModels(items)
          setFailed(!items.length)
        }
      },
      () => {
        if (active) setFailed(true)
      }
    )
    return () => {
      active = false
    }
  }, [agent, attempt])
  return (
    <div className="grid gap-2">
      <label htmlFor="bot-model" className="text-sm font-medium">
        {t("defaultModel")}
      </label>
      <select
        id="bot-model"
        className="h-9 w-full min-w-0 rounded-md border bg-background px-2 text-sm"
        value={value}
        onChange={(event) => onChange(event.target.value)}
      >
        <option value="">{t("inheritModel")}</option>
        {value && !models.some((item) => item.id === value) && (
          <option value={value}>{value}</option>
        )}
        {models.map((item) => (
          <option key={item.id} value={item.id}>
            {item.name}
          </option>
        ))}
      </select>
      {failed && (
        <button
          type="button"
          className="text-xs text-primary"
          onClick={() => retry((n) => n + 1)}
        >
          {t("retryModels")}
        </button>
      )}
    </div>
  )
}
