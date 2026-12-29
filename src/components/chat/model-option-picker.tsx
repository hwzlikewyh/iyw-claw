"use client"

import { useCallback, useMemo, useState } from "react"
import { Box, ChevronDown } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover"
import { ModelOptionList } from "@/components/chat/model-option-list"
import { ModelIcon } from "@/components/chat/model-icon"
import { useScrollbarSafeDismiss } from "@/hooks/use-scrollbar-safe-dismiss"
import {
  getRouteSelection,
  setRouteSelection as setRouteSelectionPreference,
} from "@/lib/api"
import {
  getCachedGatewayRoutePayload,
  refreshGatewayModels,
} from "@/lib/gateway-model-catalog"
import { openUrl } from "@/lib/platform"
import {
  isSameSelection,
  normalizeRouteSelection,
  parseChannelOptions,
  parseRouteGroups,
  readRouteSelection,
  routeGroupIdFromModel,
  routeGroupModelValue,
  ROUTE_GROUPS_EDIT_URL,
  writeRouteSelection,
  type ChannelOptionModel,
  type RouteGroup,
  type RouteSelection,
} from "@/lib/route-groups"
import { cn } from "@/lib/utils"
import type { ModelOptionGroup } from "@/lib/model-config-groups"
import type { AgentType, SessionConfigOptionInfo } from "@/lib/types"

interface ModelOptionPickerProps {
  option: SessionConfigOptionInfo
  /** The grouped list to show (derived `provider/` groups, or a single
   *  headerless group for a long flat list). */
  groups: ModelOptionGroup[]
  behaviorOptions?: SessionConfigOptionInfo[]
  onSelect: (configId: string, valueId: string) => void
  onBehaviorSelect?: (
    modelValue: string,
    configId: string,
    valueId: string
  ) => void
  onOpen?: () => void
  agentType?: AgentType | null
}

// Model picker Popover with the searchable list and model behavior cascade.
// The dismiss guard handles WebKit bouncing focus outside during a scrollbar drag.
export function ModelOptionPicker({
  option,
  groups,
  behaviorOptions = [],
  onSelect,
  onBehaviorSelect,
  onOpen,
  agentType,
}: ModelOptionPickerProps) {
  const t = useTranslations("Folder.chat.messageInput")
  const [open, setOpen] = useState(false)
  const [routeGroups, setRouteGroups] = useState<RouteGroup[]>([])
  const [channelOptions, setChannelOptions] = useState<ChannelOptionModel[]>([])
  const [routeSelection, setRouteSelection] =
    useState<RouteSelection>(readRouteSelection)
  const { contentRef, onPointerDownOutside, onFocusOutside } =
    useScrollbarSafeDismiss()

  /**
   * 路由组与渠道选项随模型目录接口一并下发，这里只读目录缓存，不再单独请求。
   * 目录不带路由数据（旧服务端）时清空，选择器退化为纯模型列表。
   */
  const syncRouteData = useCallback(() => {
    const payload = getCachedGatewayRoutePayload(agentType ?? undefined)
    setRouteGroups(payload ? parseRouteGroups(payload.routeGroups) : [])
    setChannelOptions(
      payload ? parseChannelOptions(payload.channelOptions) : []
    )
  }, [agentType])

  // 后端保存的选择是权威值；为空时继续沿用本机 localStorage 中的选择。
  const reconcileSelection = useCallback(async () => {
    try {
      const stored = normalizeRouteSelection(await getRouteSelection())
      if (!stored.channel) return
      const local = readRouteSelection()
      if (isSameSelection(stored, local)) return
      writeRouteSelection(stored)
      setRouteSelection(stored)
    } catch (error) {
      console.warn("[ModelOptionPicker] route selection unavailable", error)
    }
  }, [])

  const applySelection = useCallback((next: RouteSelection) => {
    const normalized = writeRouteSelection(next)
    setRouteSelection(normalized)
    void setRouteSelectionPreference(normalized.channel).catch((error) => {
      console.warn(
        "[ModelOptionPicker] failed to persist route selection",
        error
      )
    })
  }, [])

  const kind = option.kind.type === "select" ? option.kind : null
  const currentValue = kind?.current_value ?? ""
  const currentOption = useMemo(() => {
    for (const group of groups) {
      for (const opt of group.options) {
        if (opt.value === currentValue) return opt
      }
    }
    return null
  }, [groups, currentValue])
  // 路由组就是一个模型名，与模型共用同一个单选位：选中组时 currentValue 就是
  // `route-group:<id>`，模型行自然不再打勾。
  const selectedGroupId = routeGroupIdFromModel(currentValue)
  const selectedGroup = selectedGroupId
    ? (routeGroups.find((group) => group.id === selectedGroupId) ?? null)
    : null
  const currentLabel =
    selectedGroup?.name ??
    currentOption?.name ??
    (currentValue
      ? t("modelPicker.unavailable", { model: currentValue })
      : t("noModels"))

  /** 选中路由组：模型名换成 `route-group:<id>`，用哪个模型交给 Fusion。 */
  const handleRouteGroupSelect = useCallback(
    (groupId: string) => {
      const value = routeGroupModelValue(groupId)
      if (currentValue === value) return
      // 路由组自己决定渠道，账号级渠道选择对它不生效。
      if (routeSelection.channel) applySelection({ channel: null })
      onSelect(option.id, value)
    },
    [applySelection, currentValue, onSelect, option.id, routeSelection.channel]
  )

  /**
   * 渠道选择属于具体模型：换模型后回到后端默认渠道，避免把上一个模型的渠道
   * 带给新模型。路由组场景下渠道由组内策略决定，换模型不需要额外处理。
   */
  const handleModelChange = useCallback(
    (modelValue: string) => {
      if (modelValue === currentValue) return
      if (routeSelection.channel) applySelection({ channel: null })
    },
    [applySelection, currentValue, routeSelection.channel]
  )

  const handleChannelSelect = useCallback(
    (channelId: string | null) => {
      applySelection({ channel: channelId })
    },
    [applySelection]
  )

  const handleEditRouteGroups = useCallback(() => {
    void openUrl(ROUTE_GROUPS_EDIT_URL)
  }, [])

  if (!kind) return null

  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next)
        if (!next) return
        onOpen?.()
        syncRouteData()
        void reconcileSelection()
        // 目录刷新带回路由数据，刷新完成后再读一次，避免展示上次登录的旧路由组。
        void refreshGatewayModels(agentType ?? undefined).then(syncRouteData)
      }}
    >
      <PopoverTrigger asChild>
        <Button
          variant="ghost"
          size="xs"
          title={option.name}
          aria-label={
            currentLabel ? `${option.name}: ${currentLabel}` : option.name
          }
          className="min-w-0 gap-1.5 rounded-full bg-primary/10 px-2.5 text-foreground hover:bg-primary/15"
        >
          {currentOption?.iconUrl ? (
            <ModelIcon src={currentOption.iconUrl} />
          ) : (
            <Box className="size-3.5 shrink-0" />
          )}
          <span className="max-w-[10rem] truncate">{currentLabel}</span>
          <ChevronDown
            className={cn(
              "size-3 shrink-0 text-muted-foreground transition-transform",
              open && "rotate-180"
            )}
          />
        </Button>
      </PopoverTrigger>
      <PopoverContent
        ref={contentRef}
        side="top"
        align="start"
        onPointerDownOutside={onPointerDownOutside}
        onFocusOutside={onFocusOutside}
        className="w-auto max-w-[calc(100vw-1rem)] bg-transparent p-0 shadow-none ring-0"
      >
        <ModelOptionList
          groups={groups}
          agentType={agentType}
          currentValue={currentValue}
          onSelect={(value) => {
            handleModelChange(value)
            onSelect(option.id, value)
            setOpen(false)
          }}
          searchPlaceholder={t("searchModel")}
          searchAriaLabel={t("searchModelAria")}
          listAriaLabel={t("modelListLabel")}
          emptyLabel={t("noModels")}
          behaviorOptions={behaviorOptions}
          onBehaviorSelect={(modelValue, configId, valueId) => {
            handleModelChange(modelValue)
            if (modelValue !== currentValue) {
              onSelect(option.id, modelValue)
            }
            onBehaviorSelect?.(modelValue, configId, valueId)
            setOpen(false)
          }}
          routeGroups={routeGroups}
          channelOptions={channelOptions}
          routeSelection={routeSelection}
          onRouteGroupSelect={(groupId) => {
            handleRouteGroupSelect(groupId)
            setOpen(false)
          }}
          // 路由组生效时渠道由组内策略决定，模型详情面板不再提供渠道选择。
          onSelectChannel={selectedGroupId ? undefined : handleChannelSelect}
          onEditRouteGroups={handleEditRouteGroups}
          autoFocus
        />
      </PopoverContent>
    </Popover>
  )
}
