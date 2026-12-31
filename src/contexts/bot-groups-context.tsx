"use client"

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react"
import { useWorkbenchScope } from "@/components/workbench/apps/preferences"
import { useSidebarContext } from "@/contexts/sidebar-context"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import { useIsMobile } from "@/hooks/use-mobile"
import { toErrorMessage } from "@/lib/app-error"
import { listBotGroups, watchBotGroups } from "@/lib/bot-group-api"
import { useBrandVisibility } from "@/lib/brand-visibility"
import type { BotGroup, BotGroupTopic, BotProfile } from "@/lib/types"
import {
  BotDeleteDialog,
  type BotDeleteSelection,
} from "@/components/bot-groups/bot-delete-dialog"

const GROUP_KEY = "iyw-claw.bot-groups.group"
const TOPIC_KEY = "iyw-claw.bot-groups.topic"

type Selection = { groupId: number | null; topicId: number | null }
type Dialog = "create" | "profile" | "topic" | "settings" | "manageBots" | null

function readSelection(): Selection {
  try {
    return {
      groupId: Number(localStorage.getItem(GROUP_KEY)) || null,
      topicId: Number(localStorage.getItem(TOPIC_KEY)) || null,
    }
  } catch {
    return { groupId: null, topicId: null }
  }
}

function useGroupRequest(scope: string) {
  const request = useRef({ scope, revision: 0 })
  useLayoutEffect(() => {
    const active = request.current
    active.scope = scope
    return () => {
      active.scope = ""
      active.revision++
    }
  }, [scope])
  return request
}

function useGroupList(scope: string) {
  const [groups, setGroups] = useState<BotGroup[]>([])
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const request = useGroupRequest(scope)
  const reload = useCallback(async () => {
    if (!scope || request.current.scope !== scope) return
    const id = ++request.current.revision
    try {
      const next = await listBotGroups()
      if (id === request.current.revision) {
        setGroups(next)
        setError(null)
      }
    } catch (cause) {
      if (id === request.current.revision) setError(toErrorMessage(cause))
    } finally {
      if (id === request.current.revision) setLoading(false)
    }
  }, [scope, request])
  useEffect(() => {
    if (scope) return watchBotGroups("catalog", reload)
  }, [scope, reload])
  const updateGroup = useCallback(
    (next: BotGroup) => {
      if (!scope || request.current.scope !== scope) return
      request.current.revision++
      setGroups((prev) =>
        prev.some((g) => g.id === next.id)
          ? prev.map((g) => (g.id === next.id ? next : g))
          : [next, ...prev]
      )
    },
    [scope, request]
  )
  const [owner, setOwner] = useState(scope)
  if (owner !== scope) {
    setOwner(scope)
    setGroups([])
    setError(null)
    setLoading(true)
  }
  return { groups, loading, error, reload, updateGroup }
}

function useBotNavigation() {
  const visible = useBrandVisibility()
  const enabled = visible("bot-groups")
  const account = useWorkbenchScope()
  const scope = enabled ? account : ""
  const list = useGroupList(scope)
  const { routeId, setRoute } = useWorkbenchRoute()
  const { isOpen, toggle } = useSidebarContext()
  const mobile = useIsMobile()
  const [selection, select] = useState(readSelection)
  const [dialog, setDialog] = useState<Dialog>(null)
  const [deleting, setDeleting] = useState<BotDeleteSelection | null>(null)
  const [editingBot, setEditingBot] = useState<BotProfile | null>(null)
  const [collapsed, setCollapsed] = useState<ReadonlySet<number>>(new Set())
  const [owner, setOwner] = useState(scope)
  if (scope !== owner) {
    setOwner(scope)
    setDeleting(null)
    setDialog(null)
    setEditingBot(null)
    setCollapsed(new Set())
  }
  const group =
    list.groups.find((g) => g.id === selection.groupId) ?? list.groups[0]
  const topic =
    group?.topics.find((item) => item.id === selection.topicId) ??
    group?.topics[0]
  const active = routeId === "bot-groups"

  useEffect(() => {
    if (!active || !group || !topic) return
    try {
      localStorage.setItem(GROUP_KEY, String(group.id))
      localStorage.setItem(TOPIC_KEY, String(topic.id))
    } catch {
      // 存储不可用时仍可在当前窗口切换。
    }
  }, [active, group, topic])

  const open = useCallback(
    (target?: BotGroup, topicId?: number) => {
      if (target) {
        select({
          groupId: target.id,
          topicId: topicId ?? target.topics[0]?.id ?? null,
        })
        setCollapsed((prev) => {
          if (!prev.has(target.id)) return prev
          const next = new Set(prev)
          next.delete(target.id)
          return next
        })
      }
      setDialog(null)
      setRoute("bot-groups")
      if (mobile && isOpen) toggle()
    },
    [isOpen, mobile, toggle, setRoute]
  )

  const openDialog = useCallback(
    (value: Dialog, bot?: BotProfile) => {
      open()
      setEditingBot(bot ?? null)
      setDialog(value)
    },
    [open]
  )

  const createTopic = (target: BotGroup) => {
    open(target, group?.id === target.id ? topic?.id : undefined)
    setDialog("topic")
  }
  const requestDelete = (item: BotDeleteSelection) => {
    setDeleting(item)
  }
  const handleGroupCreated = (created: BotGroup) => {
    list.updateGroup(created)
    open(created)
  }
  const handleTopicCreated = (created: BotGroupTopic) => {
    const target = list.groups.find((item) => item.id === created.groupId)
    if (!target) return
    const topics = [
      created,
      ...target.topics.filter((t) => t.id !== created.id),
    ]
    list.updateGroup({ ...target, topics })
    open(target, created.id)
  }
  const toggleGroup = useCallback((id: number) => {
    setCollapsed((prev) => {
      const next = new Set(prev)
      if (prev.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  }, [])
  const rows = useMemo(
    () =>
      list.groups.flatMap((g) => [
        { kind: "bot-group" as const, groupId: g.id },
        ...(collapsed.has(g.id)
          ? []
          : g.topics.map((item) => ({
              kind: "bot-group" as const,
              groupId: g.id,
              topicId: item.id,
            }))),
      ]),
    [list.groups, collapsed]
  )

  return {
    ...list,
    group,
    topic,
    enabled,
    active,
    open,
    openDialog,
    dialog,
    setDialog,
    editingBot,
    deleting,
    setDeleting,
    requestDelete,
    handleGroupCreated,
    handleTopicCreated,
    createTopic,
    rows,
    collapsed,
    toggleGroup,
    expandGroups: () => setCollapsed(new Set()),
  }
}

const BotGroupsContext = createContext<ReturnType<
  typeof useBotNavigation
> | null>(null)

export function BotGroupsProvider({ children }: { children: ReactNode }) {
  const value = useBotNavigation()
  return (
    <BotGroupsContext.Provider value={value}>
      {children}
      {value.deleting && (
        <BotDeleteDialog
          item={value.deleting}
          onClose={() => value.setDeleting(null)}
          onDeleted={() => {
            if (value.dialog === "profile" || value.dialog === "settings")
              value.setDialog(null)
            value.setDeleting(null)
            void value.reload()
          }}
        />
      )}
    </BotGroupsContext.Provider>
  )
}

export function useBotGroups() {
  const value = useContext(BotGroupsContext)
  if (!value) throw new Error("BotGroupsProvider is missing")
  return value
}
