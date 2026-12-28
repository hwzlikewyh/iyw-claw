"use client"

import { ModelBehaviorMenu } from "@/components/chat/model-behavior-menu"
import { ModelPriceMultiplier } from "@/components/chat/model-price-multiplier"
import {
  ChannelSelectorRow,
  statusDot,
  statusLabel,
  type Translate,
} from "@/components/chat/route-group-picker"
import { useModelPanePosition } from "@/components/chat/use-model-pane-position"
import { useTranslations } from "next-intl"
import { getCachedGatewayModels } from "@/lib/gateway-model-catalog"
import {
  contextWindowLabel,
  CONTEXT_WINDOW_CONFIG_ID,
} from "@/lib/model-context-window"
import {
  effectiveMultiplier,
  modelHealth,
  selectedChannelOption,
  type ChannelOptionModel,
  type RouteSelection,
} from "@/lib/route-groups"
import { cn } from "@/lib/utils"
import type {
  AgentType,
  SessionConfigOptionInfo,
  SessionConfigSelectOptionInfo,
} from "@/lib/types"

interface ModelBehaviorPreviewPanelProps {
  model: SessionConfigSelectOptionInfo
  agentType?: AgentType | null
  options: SessionConfigOptionInfo[]
  onSelect?: (modelValue: string, configId: string, valueId: string) => void
  compact: boolean
  offset?: number
  channelOptions?: ChannelOptionModel[]
  routeSelection?: RouteSelection
  onSelectChannel?: (channelId: string | null) => void
}

const EMPTY_SELECTION: RouteSelection = { routeGroup: null, channel: null }

function ModelDetailSummary({
  model,
  agentType,
  options,
  channelOptions = [],
  routeSelection = EMPTY_SELECTION,
  onSelectChannel,
}: Pick<
  ModelBehaviorPreviewPanelProps,
  | "model"
  | "agentType"
  | "options"
  | "channelOptions"
  | "routeSelection"
  | "onSelectChannel"
>) {
  const t = useTranslations("Folder.chat.messageInput.modelPicker")
  const catalogModel = getCachedGatewayModels(agentType ?? undefined).find(
    (item) => item.id === model.value
  )
  const maximum = catalogModel?.contextWindow
  const channel = selectedChannelOption(
    model.value,
    channelOptions,
    routeSelection
  )
  const channelMultiplier = effectiveMultiplier(
    model.value,
    channelOptions,
    routeSelection
  )
  const multiplier = channelMultiplier ?? model.priceMultiplier
  const health = modelHealth(model.value, channelOptions)
  const translate = t as unknown as Translate
  return (
    <>
      <div className="space-y-1 border-b border-primary/10 px-2 pt-1 pb-3">
        <div className="flex items-center gap-2">
          <span className="text-sm font-medium break-words">{model.name}</span>
          {channelOptions.length > 0 && health !== "off" ? (
            <span className="ml-auto inline-flex shrink-0 items-center gap-1 rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground">
              <span
                className={cn("size-1.5 rounded-full", statusDot[health])}
              />
              {statusLabel(health, translate)}
            </span>
          ) : null}
        </div>
        {model.description ? (
          <p className="text-xs leading-5 text-muted-foreground break-words">
            {model.description}
          </p>
        ) : null}
      </div>
      {multiplier != null ? (
        <div className="flex items-center justify-between gap-2 px-2 py-2.5 text-sm">
          <span>
            {channel
              ? t("consumptionWithChannel", { channel: channel.name })
              : t("consumption")}
          </span>
          <ModelPriceMultiplier
            value={multiplier}
            decimals={6}
            className={cn(channel && "text-amber-600")}
          />
        </div>
      ) : null}
      {maximum &&
      !options.some((option) => option.id === CONTEXT_WINDOW_CONFIG_ID) ? (
        <div className="flex items-center justify-between gap-2 px-2 py-2.5 text-sm">
          <span>{t("context")}</span>
          <span className="text-xs text-muted-foreground">
            {contextWindowLabel(maximum)}
          </span>
        </div>
      ) : null}
      <ChannelSelectorRow
        model={model.value}
        channelOptions={channelOptions}
        selection={routeSelection}
        onSelectChannel={onSelectChannel}
      />
    </>
  )
}

export function ModelBehaviorPreviewPanel(
  props: ModelBehaviorPreviewPanelProps
) {
  const { model, options, onSelect, compact, offset } = props
  const { paneRef, style } = useModelPanePosition(compact, offset)
  return (
    <div
      data-model-pane
      ref={paneRef}
      style={style}
      className={cn("z-10 w-[15.5rem] max-w-full px-1", compact && "w-full")}
    >
      <div
        className={cn(
          "relative w-60 max-w-full rounded-2xl border border-primary/10 bg-popover p-2 text-popover-foreground shadow-lg",
          compact && "w-full"
        )}
      >
        <ModelDetailSummary {...props} />
        <ModelBehaviorMenu
          options={options}
          onSelect={
            onSelect
              ? (configId, valueId) => onSelect(model.value, configId, valueId)
              : undefined
          }
          compact={compact}
        />
      </div>
    </div>
  )
}
