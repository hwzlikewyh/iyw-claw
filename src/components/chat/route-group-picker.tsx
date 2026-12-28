"use client"

import { useState } from "react"
import { Check, ChevronRight, ExternalLink } from "lucide-react"
import { useTranslations } from "next-intl"
import { useModelPanePosition } from "@/components/chat/use-model-pane-position"
import { cn } from "@/lib/utils"
import {
  channelOptionsForModel,
  effectiveMultiplier,
  formatMultiplier,
  formatMultiplierRange,
  groupActiveMemberCount,
  groupCoversModel,
  groupHealth,
  groupMultiplierRange,
  selectedChannelOption,
  type ChannelOptionModel,
  type RouteGroup,
  type RouteSelection,
} from "@/lib/route-groups"

export type Translate = (
  key: string,
  values?: Record<string, string | number>
) => string

export const statusDot: Record<string, string> = {
  ok: "bg-emerald-500",
  warn: "bg-amber-500",
  bad: "bg-red-500",
  off: "bg-muted-foreground/40",
}

const statusPill: Record<string, string> = {
  ok: "bg-emerald-500/10 text-emerald-600",
  warn: "bg-amber-500/10 text-amber-600",
  bad: "bg-red-500/10 text-red-600",
  off: "bg-muted text-muted-foreground",
}

export function statusLabel(status: string, t: Translate): string {
  if (status === "ok") return t("healthOk")
  if (status === "warn") return t("healthWarn")
  if (status === "bad") return t("healthBad")
  return t("healthOff")
}

function routingLabel(routing: string, t: Translate): string {
  const key = `routing_${routing.trim().toLowerCase()}`
  if (
    [
      "routing_fast",
      "routing_smart",
      "routing_order",
      "routing_weight",
      "routing_rotate",
      "routing_usage",
    ].includes(key)
  ) {
    return t(key)
  }
  return routing
}

function affinityLabel(affinity: string, t: Translate): string {
  const key = `affinity_${affinity.trim().toLowerCase()}`
  if (["affinity_session", "affinity_turn", "affinity_off"].includes(key)) {
    return t(key)
  }
  return affinity
}

/** 模型下拉顶部的「我的路由组（已开启的）」区段。 */
export function RouteGroupSection({
  groups,
  channelOptions,
  selection,
  onSelect,
  onEdit,
}: {
  groups: RouteGroup[]
  channelOptions: ChannelOptionModel[]
  selection: RouteSelection
  onSelect: (groupId: string) => void
  onEdit?: () => void
}) {
  const t = useTranslations(
    "Folder.chat.messageInput.modelPicker"
  ) as unknown as Translate
  const enabled = groups.filter((group) => group.enabled)
  if (enabled.length === 0) {
    if (!onEdit) return null
    return (
      <div className="border-b border-primary/10">
        <button
          type="button"
          onClick={onEdit}
          className="flex w-full items-center gap-1 px-3 py-2.5 text-left text-[12.5px] text-primary transition-colors hover:bg-accent"
        >
          {t("routeGroupsEmpty")}
          <ChevronRight className="size-3.5" />
        </button>
      </div>
    )
  }
  return (
    <div className="border-b border-primary/10">
      <div className="px-3 pt-2 pb-1 text-xs text-muted-foreground">
        {t("routeGroupsTitle")}
      </div>
      {enabled.map((group) => {
        const selected = selection.routeGroup === group.id
        const health = groupHealth(group, channelOptions)
        return (
          <button
            key={group.id}
            type="button"
            onClick={() => onSelect(group.id)}
            className={cn(
              "flex w-full items-center gap-2.5 px-3 py-2 text-left transition-colors hover:bg-accent",
              selected && "bg-primary/10"
            )}
          >
            <span
              className="flex size-[22px] shrink-0 items-center justify-center rounded-md bg-amber-100 text-[11px] font-bold text-amber-600"
              aria-hidden
            >
              {t("routeGroupBadge")}
            </span>
            <span className="min-w-0 flex-1">
              <span
                className={cn(
                  "block truncate text-[13.5px]",
                  selected ? "font-semibold" : "font-medium"
                )}
              >
                {group.name}
              </span>
              <span className="block truncate text-[11px] text-muted-foreground">
                {t("routeGroupMembers", {
                  count: groupActiveMemberCount(group),
                })}
                {group.isDefault ? ` · ${t("routeGroupDefault")}` : ""}
              </span>
            </span>
            <span
              className={cn(
                "size-1.5 shrink-0 rounded-full",
                statusDot[health]
              )}
              aria-hidden
            />
            <span className="flex size-3.5 shrink-0 items-center">
              {selected ? <Check className="size-3.5 text-primary" /> : null}
            </span>
          </button>
        )
      })}
      {onEdit ? (
        <button
          type="button"
          onClick={onEdit}
          className="flex w-full items-center gap-1.5 px-3 py-2 text-left text-[12.5px] text-primary transition-colors hover:bg-accent"
        >
          <ExternalLink className="size-3.5" />
          {t("routeGroupEditLink")}
        </button>
      ) : null}
    </div>
  )
}

function SummaryRow({
  label,
  value,
  accent = false,
}: {
  label: string
  value: string
  accent?: boolean
}) {
  return (
    <div className="flex items-center justify-between gap-3 py-1.5 text-[13px]">
      <dt className="text-muted-foreground">{label}</dt>
      <dd
        className={cn("m-0 text-right font-medium", accent && "text-amber-600")}
      >
        {value}
      </dd>
    </div>
  )
}

/** 路由组详情卡片：路由方式、消耗倍率、条件规则、会话粘性与去编辑入口。 */
function RouteGroupSummaryCard({
  group,
  channelOptions,
  onEdit,
  currentModel,
}: {
  group: RouteGroup
  channelOptions: ChannelOptionModel[]
  onEdit?: () => void
  currentModel?: string
}) {
  const t = useTranslations(
    "Folder.chat.messageInput.modelPicker"
  ) as unknown as Translate
  const health = groupHealth(group, channelOptions)
  const range = groupMultiplierRange(group, channelOptions)
  const uncovered =
    Boolean(currentModel) && !groupCoversModel(group, currentModel as string)
  return (
    <div className="space-y-2 rounded-2xl border border-primary/10 bg-popover p-4 text-popover-foreground shadow-lg">
      <div className="flex items-center gap-2">
        <span className="text-base font-semibold break-words">
          {group.name}
        </span>
        <span className="ml-auto inline-flex shrink-0 items-center gap-1 rounded-full bg-muted px-2 py-0.5 text-[11px] text-muted-foreground">
          <span className={cn("size-1.5 rounded-full", statusDot[health])} />
          {statusLabel(health, t)}
        </span>
      </div>
      <p className="text-xs leading-5 text-muted-foreground break-words">
        {group.note || t("routeGroupNoteFallback")}
      </p>
      <dl className="m-0">
        <SummaryRow
          label={t("routeGroupRouting")}
          value={routingLabel(group.routing, t)}
        />
        {range ? (
          <SummaryRow
            label={
              range.min === range.max
                ? t("routeGroupMultiplier")
                : t("routeGroupMultiplierByChannel")
            }
            value={formatMultiplierRange(range)}
            accent
          />
        ) : null}
        {group.ruleCount > 0 ? (
          <SummaryRow
            label={t("routeGroupRules")}
            value={t("routeGroupRulesCount", { count: group.ruleCount })}
          />
        ) : null}
        {group.affinity ? (
          <SummaryRow
            label={t("routeGroupAffinity")}
            value={affinityLabel(group.affinity, t)}
          />
        ) : null}
      </dl>
      {uncovered ? (
        <p className="m-0 rounded-lg border border-amber-200 bg-amber-50 px-2 py-1.5 text-xs leading-5 text-amber-700">
          {t("routeGroupModelMismatch", { model: currentModel as string })}
        </p>
      ) : null}
      {onEdit ? (
        <>
          <div className="border-t border-primary/10" />
          <div className="flex items-center gap-2 rounded-lg bg-primary/5 px-2 py-1.5 text-xs">
            <span className="min-w-0 flex-1 text-muted-foreground">
              {t("routeGroupEditHint")}
            </span>
            <button
              type="button"
              onClick={onEdit}
              className="shrink-0 rounded-md border border-border px-2 py-1 text-xs font-medium hover:bg-accent"
            >
              {t("routeGroupEdit")}
            </button>
          </div>
        </>
      ) : null}
    </div>
  )
}

/**
 * 选中路由组时的详情面板。与模型详情面板共用同一个定位逻辑：贴着列表右侧浮出，
 * 空间不够时翻到左侧或落到列表下方，不再挤在列表底部。
 */
export function RouteGroupSummaryPanel(
  props: Parameters<typeof RouteGroupSummaryCard>[0]
) {
  const { paneRef, style } = useModelPanePosition(false)
  return (
    <div
      data-model-pane
      ref={paneRef}
      style={style}
      className="z-10 w-[15.5rem] max-w-full px-1"
    >
      <RouteGroupSummaryCard {...props} />
    </div>
  )
}

export function ChannelSelectorRow({
  model,
  channelOptions,
  selection,
  onSelectChannel,
}: {
  model: string
  channelOptions: ChannelOptionModel[]
  selection: RouteSelection
  onSelectChannel?: (channelId: string | null) => void
}) {
  const t = useTranslations(
    "Folder.chat.messageInput.modelPicker"
  ) as unknown as Translate
  const [open, setOpen] = useState(false)
  const entry = channelOptionsForModel(model, channelOptions)
  const current = selectedChannelOption(model, channelOptions, selection)
  if (!entry || !onSelectChannel) return null
  return (
    <div className="relative">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((value) => !value)}
        className={cn(
          "flex w-full items-center justify-between gap-2 rounded-lg px-2 py-2.5 text-sm hover:bg-accent",
          open && "bg-accent"
        )}
      >
        <span className="font-semibold text-amber-600">{t("channel")}</span>
        <span className="flex items-center gap-1 text-[13.5px] font-semibold">
          {current ? current.name : t("channelDefault")}
          <ChevronRight className="size-3.5 text-muted-foreground" />
        </span>
      </button>
      {open ? (
        <div className="absolute top-0 left-full z-20 ml-3 w-72 rounded-2xl border border-amber-200 bg-popover p-1.5 shadow-lg">
          <div className="px-1.5 py-1 text-[11px] text-muted-foreground">
            {t("channelHint")}
          </div>
          <ChannelChoice
            selected={!current}
            name={t("channelDefault")}
            detail={`${t("channelBackendAuto")} · ${t("channelDefaultMultiplier")} ${
              entry.defaultMultiplier != null
                ? formatMultiplier(entry.defaultMultiplier)
                : "—"
            }`}
            onSelect={() => {
              setOpen(false)
              onSelectChannel(null)
            }}
          />
          {entry.channels.map((channel) => (
            <ChannelChoice
              key={channel.id}
              selected={current?.id === channel.id}
              name={channel.name}
              status={channel.status}
              detail={`${statusLabel(channel.status, t)} · ${t(
                "channelLatency",
                {
                  ms: channel.latencyMs != null ? channel.latencyMs : "—",
                }
              )} · ${t("channelMultiplier")} ${
                channel.multiplier != null
                  ? formatMultiplier(channel.multiplier)
                  : "—"
              }`}
              disabled={channel.status === "bad"}
              onSelect={() => {
                setOpen(false)
                onSelectChannel(channel.id)
              }}
            />
          ))}
        </div>
      ) : null}
    </div>
  )
}

function ChannelChoice({
  selected,
  name,
  detail,
  status,
  disabled = false,
  onSelect,
}: {
  selected: boolean
  name: string
  detail: string
  status?: string
  disabled?: boolean
  onSelect: () => void
}) {
  const t = useTranslations(
    "Folder.chat.messageInput.modelPicker"
  ) as unknown as Translate
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onSelect}
      className={cn(
        "flex w-full items-center gap-2 rounded-lg px-1.5 py-1.5 text-left text-xs transition-colors hover:bg-accent",
        selected && "bg-accent",
        disabled && "cursor-not-allowed opacity-50"
      )}
    >
      <span
        className={cn(
          "flex size-4 shrink-0 items-center justify-center rounded-full border",
          selected ? "border-amber-600" : "border-border"
        )}
      >
        {selected ? (
          <span className="size-2 rounded-full bg-amber-600" />
        ) : null}
      </span>
      <span className="min-w-0 flex-1">
        <span
          className={cn(
            "block truncate text-[13px]",
            selected ? "font-semibold" : "font-medium"
          )}
        >
          {name}
        </span>
        <span className="block truncate text-[11px] text-muted-foreground">
          {detail}
        </span>
      </span>
      {status ? (
        <span
          className={cn(
            "inline-flex shrink-0 items-center gap-1 rounded-full px-1.5 py-0.5 text-[11px]",
            statusPill[status] ?? statusPill.off
          )}
        >
          <span className={cn("size-1.5 rounded-full", statusDot[status])} />
          {statusLabel(status, t)}
        </span>
      ) : null}
    </button>
  )
}

/** 列表行右侧的倍率覆盖值：仅在选中该模型的某个渠道时变化。 */
export function rowMultiplier(
  model: string,
  channelOptions: ChannelOptionModel[],
  selection: RouteSelection
): number | null | undefined {
  if (channelOptions.length === 0) return undefined
  return effectiveMultiplier(model, channelOptions, selection)
}
