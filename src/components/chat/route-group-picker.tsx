"use client"

import { useState } from "react"
import { Check, ChevronRight } from "lucide-react"
import { useTranslations } from "next-intl"
import { cn } from "@/lib/utils"
import {
  activeGroupChannels,
  channelOptionsForModel,
  effectiveMultiplier,
  formatMultiplierRange,
  groupActiveMemberCount,
  groupHealth,
  groupMultiplierRange,
  selectedChannelOption,
  type ChannelOptionModel,
  type RouteGroup,
  type RouteSelection,
} from "@/lib/route-groups"

type Translate = (
  key: string,
  values?: Record<string, string | number>
) => string

const statusDot: Record<string, string> = {
  ok: "bg-emerald-500",
  warn: "bg-amber-500",
  bad: "bg-red-500",
  off: "bg-muted-foreground/40",
}

function statusLabel(status: string, t: Translate): string {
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

export function RouteGroupSection({
  groups,
  channelOptions,
  selection,
  onSelect,
}: {
  groups: RouteGroup[]
  channelOptions: ChannelOptionModel[]
  selection: RouteSelection
  onSelect: (groupId: string) => void
}) {
  const t = useTranslations(
    "Folder.chat.messageInput.modelPicker"
  ) as unknown as Translate
  const enabled = groups.filter((group) => group.enabled)
  if (enabled.length === 0) return null
  return (
    <div className="border-b border-primary/10 p-1">
      <div className="px-2 pt-1 pb-0.5 text-xs font-medium text-muted-foreground">
        {t("routeGroups")}
      </div>
      {enabled.map((group) => {
        const selected = selection.routeGroup === group.id
        const health = groupHealth(group, channelOptions)
        const range = groupMultiplierRange(group, channelOptions)
        return (
          <button
            key={group.id}
            type="button"
            onClick={() => onSelect(group.id)}
            className={cn(
              "flex min-h-8 w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-sm transition-colors hover:bg-accent",
              selected && "bg-primary/10 text-foreground"
            )}
          >
            <span
              className={cn(
                "size-1.5 shrink-0 rounded-full",
                statusDot[health]
              )}
              aria-hidden
            />
            <span
              className={cn(
                "min-w-0 flex-1 truncate",
                selected && "font-semibold"
              )}
            >
              {group.name}
            </span>
            {group.isDefault ? (
              <span className="shrink-0 rounded-full bg-primary/10 px-1.5 text-[10px] text-primary">
                {t("routeGroupDefault")}
              </span>
            ) : null}
            <span className="shrink-0 text-[11px] text-muted-foreground tabular-nums">
              {range ? formatMultiplierRange(range) : null}
            </span>
            <span className="shrink-0 text-[11px] text-muted-foreground">
              {t("routeGroupMembers", { count: groupActiveMemberCount(group) })}
            </span>
            <span className="flex size-3.5 shrink-0 items-center">
              {selected ? <Check className="size-3.5 text-primary" /> : null}
            </span>
          </button>
        )
      })}
    </div>
  )
}

export function RouteGroupSummaryPanel({
  group,
  channelOptions,
  onEdit,
}: {
  group: RouteGroup
  channelOptions: ChannelOptionModel[]
  onEdit?: () => void
}) {
  const t = useTranslations(
    "Folder.chat.messageInput.modelPicker"
  ) as unknown as Translate
  const health = groupHealth(group, channelOptions)
  const range = groupMultiplierRange(group, channelOptions)
  const channels = activeGroupChannels(group, channelOptions)
  return (
    <div className="space-y-2 rounded-2xl border border-primary/10 bg-popover p-3 text-popover-foreground shadow-lg">
      <div className="flex items-center gap-2">
        <span className="text-sm font-medium break-words">{group.name}</span>
        <span className="ml-auto inline-flex items-center gap-1 text-[11px] text-muted-foreground">
          <span className={cn("size-1.5 rounded-full", statusDot[health])} />
          {statusLabel(health, t)}
        </span>
      </div>
      {group.note ? (
        <p className="text-xs leading-5 text-muted-foreground break-words">
          {group.note}
        </p>
      ) : null}
      <div className="flex items-center justify-between gap-2 text-xs">
        <span className="text-muted-foreground">{t("routeGroupRouting")}</span>
        <span>{routingLabel(group.routing, t)}</span>
      </div>
      {range ? (
        <div className="flex items-center justify-between gap-2 text-xs">
          <span className="text-muted-foreground">
            {t("routeGroupMultiplierRange")}
          </span>
          <span className="tabular-nums">{formatMultiplierRange(range)}</span>
        </div>
      ) : null}
      <div className="flex flex-wrap gap-1">
        {channels.map((channel) => (
          <span
            key={channel.id}
            className="inline-flex items-center gap-1 rounded-full bg-muted px-1.5 py-0.5 text-[11px] text-muted-foreground"
          >
            <span
              className={cn("size-1.5 rounded-full", statusDot[channel.status])}
            />
            {channel.name}
          </span>
        ))}
      </div>
      {onEdit ? (
        <div className="flex items-center justify-between gap-2 rounded-lg bg-primary/5 px-2 py-1.5 text-xs">
          <span className="text-muted-foreground">
            {t("routeGroupEditHint")}
          </span>
          <button
            type="button"
            onClick={onEdit}
            className="rounded-md border border-border px-2 py-1 text-xs font-medium hover:bg-accent"
          >
            {t("routeGroupEdit")}
          </button>
        </div>
      ) : null}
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
        <span>{t("channel")}</span>
        <span className="flex items-center gap-1 text-xs font-medium">
          {current ? current.name : t("channelDefault")}
          <ChevronRight className="size-3.5 text-muted-foreground" />
        </span>
      </button>
      {open ? (
        <div className="absolute top-0 left-full z-20 ml-3 w-72 rounded-2xl border border-primary/10 bg-popover p-1.5 shadow-lg">
          <div className="px-1.5 py-1 text-[11px] text-muted-foreground">
            {t("channelHint")}
          </div>
          <ChannelChoice
            selected={!current}
            name={t("channelDefault")}
            detail={`${t("channelBackendAuto")} · ${t("consumption")} ${
              entry.defaultMultiplier != null
                ? `${Number(entry.defaultMultiplier.toFixed(6))}x`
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
              detail={`${statusLabel(channel.status, t)} · ${
                channel.latencyMs != null
                  ? t("channelLatency", { ms: channel.latencyMs })
                  : "—"
              } · ${channel.multiplier != null ? `${Number(channel.multiplier.toFixed(6))}x` : "—"}`}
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
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onSelect}
      className={cn(
        "flex w-full items-center gap-2 rounded-lg px-1.5 py-1.5 text-left text-xs transition-colors hover:bg-accent",
        selected && "bg-primary/10",
        disabled && "cursor-not-allowed opacity-50"
      )}
    >
      <span className="flex size-4 shrink-0 items-center justify-center rounded-full border border-border">
        {selected ? <span className="size-2 rounded-full bg-primary" /> : null}
      </span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-[13px] font-medium">{name}</span>
        <span className="block truncate text-[11px] text-muted-foreground">
          {detail}
        </span>
      </span>
      {status ? (
        <span
          className={cn("size-1.5 shrink-0 rounded-full", statusDot[status])}
        />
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
