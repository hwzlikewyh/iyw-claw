import { Box } from "lucide-react"
import { useTranslations } from "next-intl"
import { ModelIcon } from "@/components/chat/model-icon"
import type { GatewayModel } from "@/lib/gateway-model-parser"
import { findUsageModel } from "@/lib/session-usage-display"
import type { SessionConfigOptionInfo } from "@/lib/types"
import {
  isModelConfigOption,
  modelDisplayName,
} from "@/lib/model-config-groups"

function publishedName(id?: string, label?: string) {
  const name = label?.trim()
  if (!id || !name) return null
  const normalize = (value: string) =>
    value
      .trim()
      .toLowerCase()
      .replace(/^iyw-claw\//, "")
  return normalize(id) === normalize(name) ? null : name
}

function findModelAlias(
  models: GatewayModel[],
  value: string,
  { promptModel, billedNames }: Pick<LabelProps, "promptModel" | "billedNames">
) {
  const terms = value.toLowerCase().match(/[a-z0-9]+/g) ?? []
  if (terms.length < 2) return null
  const matches = models.filter((item) => {
    const words = item.id.toLowerCase().match(/[a-z0-9]+/g) ?? []
    let next = 0
    for (const word of words) {
      if (word === terms[next]) next += 1
    }
    return next === terms.length
  })
  if (matches.length === 1) return matches[0]
  const billed = matches.filter((candidate) =>
    billedNames?.includes(candidate.name)
  )
  if (billed.length === 1) return billed[0]
  return findUsageModel(matches, promptModel ?? null)
}

interface LabelProps {
  model: string
  options?: SessionConfigOptionInfo[]
  gatewayModels?: GatewayModel[]
  promptModel?: string | null
  billedNames?: string[]
}

export function TurnModelLabel(props: LabelProps) {
  const t = useTranslations("ChatChannelSettings.runtime")
  const { options, gatewayModels = [] } = props
  const model = props.model.trim().replace(/^iyw-claw\//i, "")
  const config = options?.find(isModelConfigOption)
  const choices = config
    ? [
        ...config.kind.options,
        ...config.kind.groups.flatMap((group) => group.options),
      ]
    : []
  const resolvedName = modelDisplayName(options, model)
  const selected =
    choices.find((option) => option.value === model || option.name === model) ??
    [...choices]
      .sort((a, b) => b.value.length - a.value.length)
      .find((option) => model.startsWith(option.value + "-")) ??
    choices.find((option) => option.name === resolvedName)
  const catalogModel =
    findUsageModel(gatewayModels, model) ??
    gatewayModels.find((item) => item.name === model) ??
    findModelAlias(gatewayModels, model, props)
  // 多个版本共用上游简称时保留系列名，不把当前选择或原始 ID 当成回复名称。
  const displayName =
    publishedName(catalogModel?.id, catalogModel?.name) ??
    publishedName(selected?.value, selected?.name) ??
    (model.toLowerCase() === "deepseek-flash"
      ? "DeepSeek Flash"
      : t("unknownModel"))
  const iconUrl = catalogModel?.iconUrl || selected?.iconUrl
  return (
    <span
      className="inline-flex min-h-8 min-w-0 max-w-full items-center gap-1.5 px-1"
      translate="no"
    >
      {iconUrl ? (
        <ModelIcon src={iconUrl} className="size-3.5" />
      ) : (
        <Box aria-hidden="true" className="size-3.5 shrink-0" />
      )}
      <span className="break-words">{displayName}</span>
    </span>
  )
}
