"use client"

import { useCallback, useState } from "react"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { LinkedGroup } from "./linked-group"
import { useWorkbenchApps } from "./provider"
import { useLinkedGroup } from "./task-status"

export type GroupAddress = { entryId: string; topicId?: number }
const keyFor = ({ entryId, topicId }: GroupAddress) =>
  entryId + "/" + (topicId ?? "new")

// 普通文字沿用群聊的草稿存储。仅保留仍有附件、嵌入引用或正在提交的输入框。
function useRetainedGroups(active?: GroupAddress) {
  const [drafts, set] = useState(() => new Map<string, GroupAddress>())
  const retain = useCallback((item: GroupAddress, keep: boolean) => {
    const key = keyFor(item)
    set((previous) => {
      if (keep === previous.has(key)) return previous
      const next = new Map(previous)
      if (keep) next.set(key, item)
      else next.delete(key)
      return next
    })
  }, [])
  const entries = new Map(drafts)
  if (active) entries.set(keyFor(active), active)
  return { entries, retain }
}

export function GroupDrafts({
  sent,
  expand,
}: {
  sent: () => void
  expand: () => void
}) {
  const { launch, dock, full, entries: available } = useWorkbenchApps()
  const { enabled } = useBotGroups()
  const [selected, setSelected] = useState<Record<string, number>>({})
  const id = full && dock?.kind === "group" ? launch?.entry.id : undefined
  const group = useLinkedGroup(id ?? "")
  const topic =
    group?.topics.find((item) => id && item.id === selected[id]) ??
    group?.topics[0]
  const active = id ? { entryId: id, topicId: topic?.id } : undefined
  const { entries, retain } = useRetainedGroups(active)
  if (!enabled) return null
  return Array.from(entries, ([key, address]) => {
    const { entryId } = address
    if (!available.has(entryId)) return null
    return (
      <LinkedGroup
        key={key}
        {...address}
        select={(topicId) =>
          setSelected((old) => ({ ...old, [entryId]: topicId }))
        }
        visible={!!active && key === keyFor(active)}
        retain={retain}
        quick={!dock?.wide}
        sent={sent}
        expand={expand}
      />
    )
  })
}
