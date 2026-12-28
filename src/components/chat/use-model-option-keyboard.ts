import { useCallback } from "react"
import type { ModelOptionRow } from "@/lib/model-config-groups"
import type {
  SessionConfigOptionInfo,
  SessionConfigSelectOptionInfo,
} from "@/lib/types"

interface ModelOptionKeyboardParams {
  rows: ModelOptionRow[]
  /** 能被选中（上下键 / Enter）的行下标：模型行与路由组行。 */
  selectableRowIndices: number[]
  activeIndexClamped: number
  selectableCount: number
  currentValue: string
  moveActiveTo: (next: number) => void
  onSelect: (value: string) => void
  onSelectRouteGroup?: (groupId: string) => void
  behaviorOptionsForModel: (
    model: SessionConfigSelectOptionInfo
  ) => SessionConfigOptionInfo[]
  showBehavior: (modelValue: string) => void
}

export function useModelOptionKeyboard({
  rows,
  selectableRowIndices,
  activeIndexClamped,
  selectableCount,
  currentValue,
  moveActiveTo,
  onSelect,
  onSelectRouteGroup,
  behaviorOptionsForModel,
  showBehavior,
}: ModelOptionKeyboardParams) {
  return useCallback(
    (event: React.KeyboardEvent<HTMLInputElement>) => {
      if (event.nativeEvent.isComposing || event.key === "Process") return
      switch (event.key) {
        case "ArrowDown":
          event.preventDefault()
          moveActiveTo(activeIndexClamped + 1)
          break
        case "ArrowUp":
          event.preventDefault()
          moveActiveTo(activeIndexClamped - 1)
          break
        case "Home":
          event.preventDefault()
          moveActiveTo(0)
          break
        case "End":
          event.preventDefault()
          moveActiveTo(selectableCount - 1)
          break
        case "Enter": {
          const rowIndex = selectableRowIndices[activeIndexClamped]
          const row = rowIndex != null ? rows[rowIndex] : undefined
          if (row?.kind === "routeGroup") {
            event.preventDefault()
            onSelectRouteGroup?.(row.group.id)
            break
          }
          if (row?.kind !== "option") break
          event.preventDefault()
          if (
            row.option.value === currentValue &&
            behaviorOptionsForModel(row.option).length > 0
          ) {
            showBehavior(row.option.value)
          } else {
            onSelect(row.option.value)
          }
          break
        }
        default:
          break
      }
    },
    [
      activeIndexClamped,
      behaviorOptionsForModel,
      currentValue,
      moveActiveTo,
      onSelect,
      onSelectRouteGroup,
      selectableCount,
      selectableRowIndices,
      rows,
      showBehavior,
    ]
  )
}
