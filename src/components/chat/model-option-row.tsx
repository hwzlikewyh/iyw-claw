"use client"

import { Box, Check } from "lucide-react"
import { useTranslations } from "next-intl"
import { ModelIcon } from "@/components/chat/model-icon"
import { ModelPriceMultiplier } from "@/components/chat/model-price-multiplier"
import { statusDot, type Translate } from "@/components/chat/route-group-picker"
import { cn } from "@/lib/utils"
import type { RouteGroup } from "@/lib/route-groups"
import type { SessionConfigSelectOptionInfo } from "@/lib/types"

interface ModelOptionRowProps {
  option: SessionConfigSelectOptionInfo
  selected: boolean
  active: boolean
  id: string
  onPreview: () => void
  onSelect: () => void
  /** 选中渠道后的倍率；未选择渠道时沿用模型默认倍率。 */
  displayMultiplier?: number | null
}

function ModelOptionContent({
  option,
  selected,
  displayMultiplier,
}: Pick<ModelOptionRowProps, "option" | "selected" | "displayMultiplier">) {
  const t = useTranslations("Folder.chat.messageInput.modelPicker")
  return (
    <>
      <span
        className={cn("min-w-0 flex-1 truncate", selected && "font-semibold")}
      >
        {option.name}
      </span>
      {option.modelBehavior?.reasoningOptions.length ? (
        <span className="shrink-0 rounded-full bg-primary/10 px-1.5 text-[10px] text-primary">
          {t("reasoning")}
        </span>
      ) : null}
      <ModelPriceMultiplier
        value={displayMultiplier ?? option.priceMultiplier}
        decimals={6}
        className={cn(
          "w-20 text-[11px]",
          selected && "font-semibold text-amber-600"
        )}
      />
      <span className="flex size-3.5 shrink-0 items-center">
        {selected ? <Check className="size-3.5 text-primary" /> : null}
      </span>
    </>
  )
}

export function ModelOptionRow({
  option,
  selected,
  active,
  id,
  onPreview,
  onSelect,
  displayMultiplier,
}: ModelOptionRowProps) {
  return (
    <button
      type="button"
      role="option"
      id={id}
      aria-selected={selected}
      title={option.name}
      onMouseEnter={onPreview}
      onFocus={onPreview}
      onClick={onSelect}
      className={cn(
        "flex min-h-8 w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-sm transition-colors",
        active && "bg-accent",
        selected && "bg-primary/10 text-foreground"
      )}
    >
      {option.iconUrl ? (
        <ModelIcon src={option.iconUrl} />
      ) : (
        <Box className="size-4 shrink-0 text-muted-foreground" />
      )}
      <ModelOptionContent
        option={option}
        selected={selected}
        displayMultiplier={displayMultiplier}
      />
    </button>
  )
}

/**
 * 路由组行：与模型行同样的行高、缩进与勾选位，占同一个单选列表位。
 * 右侧一栏与模型行的倍率列对齐，显示组内可用渠道的最低倍率（区间时前缀 `~`，
 * 完整区间在详情面板里）；没有可用渠道时留空。
 */
export function RouteGroupOptionRow({
  group,
  selected,
  active,
  id,
  multiplierRange,
  health,
  onPreview,
  onSelect,
}: {
  group: RouteGroup
  selected: boolean
  active: boolean
  id: string
  multiplierRange: { min: number; max: number } | null
  health: string
  onPreview: () => void
  onSelect: () => void
}) {
  const t = useTranslations(
    "Folder.chat.messageInput.modelPicker"
  ) as unknown as Translate
  return (
    <button
      type="button"
      role="option"
      id={id}
      aria-selected={selected}
      title={group.name}
      onMouseEnter={onPreview}
      onFocus={onPreview}
      onClick={onSelect}
      className={cn(
        "flex min-h-8 w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-sm transition-colors",
        active && "bg-accent",
        selected && "bg-primary/10 text-foreground"
      )}
    >
      <span
        className="flex size-4 shrink-0 items-center justify-center rounded-sm bg-amber-100 text-[10px] font-bold text-amber-600"
        aria-hidden
      >
        {t("routeGroupBadge")}
      </span>
      <span
        className={cn("min-w-0 flex-1 truncate", selected && "font-semibold")}
      >
        {group.name}
      </span>
      {/* 固定宽度的一栏：没有倍率时也占位，行尾与模型行的倍率列对齐。 */}
      <span className="flex w-20 shrink-0 items-center justify-end gap-1">
        <span
          className={cn("size-1.5 shrink-0 rounded-full", statusDot[health])}
          aria-hidden
        />
        {multiplierRange?.min !== multiplierRange?.max ? (
          <span className="text-[11px] text-muted-foreground" aria-hidden>
            ~
          </span>
        ) : null}
        <ModelPriceMultiplier
          value={multiplierRange?.min}
          decimals={6}
          className={cn(
            "w-auto text-[11px]",
            selected && "font-semibold text-amber-600"
          )}
        />
      </span>
      <span className="flex size-3.5 shrink-0 items-center">
        {selected ? <Check className="size-3.5 text-primary" /> : null}
      </span>
    </button>
  )
}
