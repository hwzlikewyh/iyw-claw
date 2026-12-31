"use client"

import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react"
import { useWorkbenchScope } from "@/components/workbench/apps/preferences"
import { toErrorMessage } from "@/lib/app-error"
import { getConversationBotGroup, watchBotGroups } from "@/lib/bot-group-api"
import type { BotGroup } from "@/lib/types"

type Room = {
  scope: string
  id: number
  group: BotGroup | null
  error?: string
}

function useRoomSubscription(enabled: boolean, reload: () => Promise<void>) {
  useEffect(() => {
    if (!enabled) return
    const dispose = watchBotGroups("catalog", reload)
    window.addEventListener("focus", reload)
    return () => {
      dispose()
      window.removeEventListener("focus", reload)
    }
  }, [enabled, reload])
}

function useRoomOwner(scope: string, id: number | null, enabled: boolean) {
  const ref = useRef({ scope, id, revision: 0 })
  useLayoutEffect(() => {
    const current = ref.current
    current.scope = scope
    current.id = id
    return () => {
      current.revision++
    }
  }, [scope, id, enabled])
  return ref
}

// 详情页和项目状态使用同一套会话归属条件。不同账号和后端的会话编号可能相同。
export function useConversationRoom(id: number | null, enabled: boolean) {
  const scope = useWorkbenchScope()
  const [room, setRoom] = useState<Room>()
  const owner = useRoomOwner(scope, id, enabled)
  const reload = useCallback(async () => {
    if (
      !enabled ||
      !id ||
      !scope ||
      owner.current.scope !== scope ||
      owner.current.id !== id
    )
      return
    const request = ++owner.current.revision
    try {
      const group = await getConversationBotGroup(id)
      if (request === owner.current.revision)
        setRoom({
          scope,
          id,
          group: group?.conversationId === id ? group : null,
        })
    } catch (cause) {
      if (request === owner.current.revision)
        setRoom((last) => {
          const group =
            last?.scope === scope && last.id === id ? last.group : null
          return { scope, id, group, error: toErrorMessage(cause) }
        })
    }
  }, [id, scope, enabled, owner])
  useRoomSubscription(!!scope && !!id && enabled, reload)
  const apply = (next: BotGroup) => {
    const current = owner.current
    if (!next.conversationId || current.scope !== scope) return
    if (current.id && current.id !== next.conversationId) return
    ++current.revision
    setRoom({ scope, id: next.conversationId, group: next })
  }
  const match = room?.scope === scope && room.id === id ? room : undefined
  return {
    room: match?.group ?? null,
    loading: !!id && !match,
    reload,
    error: match?.error ?? null,
    apply,
  }
}
