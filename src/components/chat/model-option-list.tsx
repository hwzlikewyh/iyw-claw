"use client"

import { useCallback, useId, useMemo, useRef, useState } from "react"
import { ExternalLink, Search } from "lucide-react"
import { useTranslations } from "next-intl"
import { Virtualizer, type VirtualizerHandle } from "virtua"
import { cn } from "@/lib/utils"
import { ScrollArea } from "@/components/ui/scroll-area"
import {
  ModelOptionRow,
  RouteGroupOptionRow,
} from "@/components/chat/model-option-row"
import { ModelFastModeToggle } from "@/components/chat/model-picker-controls"
import { ModelBehaviorPreviewPanel } from "@/components/chat/model-behavior-preview-panel"
import { RouteGroupSummaryPanel } from "@/components/chat/route-group-picker"
import { useModelOptionKeyboard } from "@/components/chat/use-model-option-keyboard"
import {
  filterModelGroups,
  filterRouteGroups,
  flattenModelGroups,
  type ModelOptionGroup,
} from "@/lib/model-config-groups"
import {
  effectiveMultiplier,
  groupHealth,
  groupMultiplierRange,
  routeGroupIdFromModel,
  routeGroupModelValue,
  type ChannelOptionModel,
  type RouteGroup,
  type RouteSelection,
} from "@/lib/route-groups"
import type { AgentType, SessionConfigOptionInfo } from "@/lib/types"
import { useModelBehaviorPreview } from "@/components/chat/use-model-behavior-preview"

interface ModelOptionListProps {
  groups: ModelOptionGroup[]
  currentValue: string
  onSelect: (value: string) => void
  searchPlaceholder: string
  searchAriaLabel: string
  listAriaLabel: string
  emptyLabel: string
  behaviorOptions?: SessionConfigOptionInfo[]
  onBehaviorSelect?: (
    modelValue: string,
    configId: string,
    valueId: string
  ) => void
  compact?: boolean
  /** Focus the search box on mount (the wide popover opens straight into it). */
  autoFocus?: boolean
  agentType?: AgentType | null
  routeGroups?: RouteGroup[]
  channelOptions?: ChannelOptionModel[]
  routeSelection?: RouteSelection
  onRouteGroupSelect?: (groupId: string) => void
  onSelectChannel?: (channelId: string | null) => void
  onEditRouteGroups?: () => void
}

const ROW_ESTIMATE_PX = 32
const MAX_LIST_HEIGHT_PX = 320
const EMPTY_SELECTION: RouteSelection = { channel: null }

export function ModelOptionList({
  groups,
  currentValue,
  onSelect,
  searchPlaceholder,
  searchAriaLabel,
  listAriaLabel,
  emptyLabel,
  behaviorOptions = [],
  onBehaviorSelect,
  compact = false,
  autoFocus = false,
  agentType,
  routeGroups = [],
  channelOptions = [],
  routeSelection = EMPTY_SELECTION,
  onRouteGroupSelect,
  onSelectChannel,
  onEditRouteGroups,
}: ModelOptionListProps) {
  const t = useTranslations("Folder.chat.messageInput.modelPicker")
  const [query, setQuery] = useState("")
  const [previewGroupId, setPreviewGroupId] = useState<string | null>(null)
  const listRef = useRef<HTMLDivElement>(null)
  const [previewOffset, setPreviewOffset] = useState(0)
  const virtualizerRef = useRef<VirtualizerHandle>(null)
  const viewportRef = useRef<HTMLElement | null>(null)
  const [viewportEl, setViewportEl] = useState<HTMLElement | null>(null)
  const handleViewportRef = useCallback((element: HTMLElement | null) => {
    viewportRef.current = element
    setViewportEl(element)
  }, [])
  const baseId = useId()
  const listId = `${baseId}-list`
  const optionId = useCallback(
    (optionIndex: number) => `${baseId}-opt-${optionIndex}`,
    [baseId]
  )

  // 路由组与模型共用一个列表：只有已开启的组才占行，且仅在调用方能处理选择时渲染。
  const enabledRouteGroups = useMemo(
    () =>
      onRouteGroupSelect ? routeGroups.filter((group) => group.enabled) : [],
    [onRouteGroupSelect, routeGroups]
  )
  const rows = useMemo(
    () =>
      flattenModelGroups(
        filterModelGroups(groups, query),
        filterRouteGroups(enabledRouteGroups, query)
      ),
    [groups, query, enabledRouteGroups]
  )
  // 路由组行与模型行一样可上下键选中、Enter 确认。
  const selectableRowIndices = useMemo(
    () =>
      rows.flatMap((row, index) =>
        row.kind === "option" || row.kind === "routeGroup" ? [index] : []
      ),
    [rows]
  )
  const modelOptions = useMemo(
    () => rows.flatMap((row) => (row.kind === "option" ? [row.option] : [])),
    [rows]
  )
  const selectableKeys = useMemo(
    () => selectableRowIndices.map((rowIndex) => rows[rowIndex].key),
    [rows, selectableRowIndices]
  )
  const currentModelKey =
    rows.find(
      (row) => row.kind === "option" && row.option.value === currentValue
    )?.key ?? null
  const selectableCount = selectableRowIndices.length
  // 活动行按 key 记录而不是按下标：路由组行随目录刷新异步到达并整体前置，
  // 下标会指到别的行上。key 不在当前结果里时回落到第一行。
  const [activeKey, setActiveKey] = useState<string | null>(
    () => currentModelKey
  )
  const activeIndex = useMemo(() => {
    const index = activeKey ? selectableKeys.indexOf(activeKey) : -1
    return index >= 0 ? index : 0
  }, [activeKey, selectableKeys])
  const {
    behaviorModelValue,
    setBehaviorModelValue,
    behaviorOptionsForModel,
    activeBehaviorOptions,
    activeModel,
  } = useModelBehaviorPreview(
    modelOptions,
    currentValue,
    behaviorOptions,
    agentType
  )
  const selectableIndexByRow = useMemo(() => {
    const map = new Map<number, number>()
    selectableRowIndices.forEach((rowIndex, selectableIndex) =>
      map.set(rowIndex, selectableIndex)
    )
    return map
  }, [selectableRowIndices])

  const activeIndexClamped =
    selectableCount === 0 ? 0 : Math.min(activeIndex, selectableCount - 1)
  // 路由组就是一个模型名：与模型共用同一个单选位，组选中时模型行不再打勾。
  const selectedGroupId = routeGroupIdFromModel(currentValue)
  const selectedGroup = selectedGroupId
    ? (routeGroups.find((group) => group.id === selectedGroupId) ?? null)
    : null
  const previewGroup = previewGroupId
    ? (routeGroups.find((group) => group.id === previewGroupId) ?? null)
    : null
  const panelGroup = previewGroup ?? selectedGroup

  const moveActiveTo = useCallback(
    (next: number) => {
      if (selectableCount === 0) return
      const clamped = Math.max(0, Math.min(selectableCount - 1, next))
      const row = rows[selectableRowIndices[clamped]]
      setActiveKey(selectableKeys[clamped] ?? null)
      setBehaviorModelValue(row?.kind === "option" ? row.option.value : null)
      setPreviewGroupId(row?.kind === "routeGroup" ? row.group.id : null)
      virtualizerRef.current?.scrollToIndex(selectableRowIndices[clamped], {
        align: "nearest",
      })
    },
    [
      selectableCount,
      selectableKeys,
      selectableRowIndices,
      rows,
      setBehaviorModelValue,
      setPreviewGroupId,
    ]
  )

  const handleKeyDown = useModelOptionKeyboard({
    rows,
    selectableRowIndices,
    activeIndexClamped,
    selectableCount,
    currentValue,
    moveActiveTo,
    onSelect,
    onSelectRouteGroup: onRouteGroupSelect,
    behaviorOptionsForModel,
    showBehavior: setBehaviorModelValue,
  })

  const listHeight = Math.min(
    MAX_LIST_HEIGHT_PX,
    Math.max(rows.length, 1) * ROW_ESTIMATE_PX
  )

  const activeFlatIndex = selectableRowIndices[activeIndexClamped]

  return (
    <div
      ref={listRef}
      className={cn(
        "relative flex min-w-0 flex-col",
        compact && "max-h-[min(60vh,24rem)] w-full overflow-y-auto"
      )}
      onMouseLeave={() => {
        setBehaviorModelValue(null)
        setPreviewGroupId(null)
      }}
    >
      <div
        className={cn(
          "flex min-w-0 flex-col overflow-hidden rounded-2xl border border-primary/10 bg-popover text-popover-foreground shadow-lg",
          compact ? "w-full" : "w-[21rem] max-w-full max-sm:w-full"
        )}
      >
        <ModelFastModeToggle
          options={behaviorOptions}
          onSelect={
            onBehaviorSelect
              ? (configId, valueId) =>
                  onBehaviorSelect(currentValue, configId, valueId)
              : undefined
          }
        />
        <div className="flex items-center gap-2 border-b border-primary/10 px-3 py-2">
          <Search className="size-4 shrink-0 text-muted-foreground" />
          <input
            type="text"
            value={query}
            autoFocus={autoFocus}
            spellCheck={false}
            autoComplete="off"
            role="combobox"
            aria-expanded
            aria-controls={listId}
            aria-activedescendant={
              selectableCount > 0 ? optionId(activeIndexClamped) : undefined
            }
            aria-label={searchAriaLabel}
            placeholder={searchPlaceholder}
            onChange={(event) => {
              setQuery(event.target.value)
              setActiveKey(null)
              setBehaviorModelValue(null)
              setPreviewGroupId(null)
            }}
            onKeyDown={handleKeyDown}
            className="w-full bg-transparent text-sm outline-none placeholder:text-muted-foreground"
          />
        </div>

        {selectableCount === 0 ? (
          <div className="px-3 py-6 text-center text-sm text-muted-foreground">
            {emptyLabel}
          </div>
        ) : (
          <div style={{ height: listHeight }}>
            <ScrollArea onViewportRef={handleViewportRef} className="h-full">
              <div
                role="listbox"
                id={listId}
                aria-label={listAriaLabel}
                className="p-1"
              >
                {viewportEl ? (
                  <Virtualizer
                    ref={virtualizerRef}
                    scrollRef={viewportRef}
                    keepMounted={
                      activeFlatIndex != null ? [activeFlatIndex] : undefined
                    }
                  >
                    {rows.map((row, flatIndex) => {
                      if (row.kind === "divider") {
                        return (
                          <div
                            key={row.key}
                            role="presentation"
                            className="px-2 py-1"
                          >
                            <div className="border-t border-border" />
                          </div>
                        )
                      }
                      if (row.kind === "header") {
                        return (
                          <div
                            key={row.key}
                            role="presentation"
                            className="truncate px-2 pt-2 pb-0.5 text-xs font-medium text-muted-foreground"
                          >
                            {row.name}
                          </div>
                        )
                      }
                      const selectableIndex =
                        selectableIndexByRow.get(flatIndex) ?? 0
                      if (row.kind === "routeGroup") {
                        return (
                          <RouteGroupOptionRow
                            key={row.key}
                            group={row.group}
                            selected={
                              currentValue ===
                              routeGroupModelValue(row.group.id)
                            }
                            active={selectableIndex === activeIndexClamped}
                            id={optionId(selectableIndex)}
                            multiplierRange={groupMultiplierRange(
                              row.group,
                              channelOptions
                            )}
                            health={groupHealth(row.group, channelOptions)}
                            onPreview={() => {
                              setActiveKey(row.key)
                              setBehaviorModelValue(null)
                              setPreviewGroupId(row.group.id)
                            }}
                            onSelect={() => onRouteGroupSelect?.(row.group.id)}
                          />
                        )
                      }
                      const selected = row.option.value === currentValue
                      const active = selectableIndex === activeIndexClamped
                      const channelMultiplier =
                        channelOptions.length > 0 &&
                        !selectedGroupId &&
                        routeSelection.channel
                          ? effectiveMultiplier(
                              row.option.value,
                              channelOptions,
                              routeSelection
                            )
                          : null
                      return (
                        <ModelOptionRow
                          key={row.key}
                          option={row.option}
                          selected={selected}
                          active={active}
                          id={optionId(selectableIndex)}
                          displayMultiplier={
                            channelMultiplier ?? row.option.priceMultiplier
                          }
                          onPreview={() => {
                            setActiveKey(row.key)
                            setBehaviorModelValue(row.option.value)
                            setPreviewGroupId(null)
                            const bounds = document
                              .getElementById(optionId(selectableIndex))
                              ?.getBoundingClientRect()
                            const listBounds =
                              listRef.current?.getBoundingClientRect()
                            setPreviewOffset(
                              bounds && listBounds
                                ? bounds.top - listBounds.top
                                : 0
                            )
                          }}
                          onSelect={() => {
                            const rowBehaviorOptions = behaviorOptionsForModel(
                              row.option
                            )
                            if (selected && rowBehaviorOptions.length > 0) {
                              setBehaviorModelValue(row.option.value)
                              return
                            }
                            onSelect(row.option.value)
                          }}
                        />
                      )
                    })}
                  </Virtualizer>
                ) : null}
              </div>
            </ScrollArea>
          </div>
        )}
        {onEditRouteGroups ? (
          <button
            type="button"
            onClick={onEditRouteGroups}
            className="flex w-full items-center gap-1.5 border-t border-primary/10 px-3 py-2 text-left text-[12.5px] text-primary transition-colors hover:bg-accent"
          >
            <ExternalLink className="size-3.5" />
            {t("routeGroupEditLink")}
          </button>
        ) : null}
      </div>
      {panelGroup ? (
        <RouteGroupSummaryPanel
          group={panelGroup}
          channelOptions={channelOptions}
          onEdit={onEditRouteGroups}
        />
      ) : activeModel ? (
        <ModelBehaviorPreviewPanel
          key={behaviorModelValue}
          model={activeModel}
          agentType={agentType}
          offset={previewOffset}
          options={activeBehaviorOptions}
          onSelect={onBehaviorSelect}
          compact={compact}
          channelOptions={channelOptions}
          routeSelection={routeSelection}
          onSelectChannel={onSelectChannel}
        />
      ) : null}
    </div>
  )
}
