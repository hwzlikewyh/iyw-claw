"use client"

import { useCallback, useEffect, useState, useSyncExternalStore } from "react"
import {
  useConnectionStore,
  type ConnectionState,
} from "@/contexts/acp-connections-context"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { useConversationRoom } from "@/components/bot-groups/use-conversation-room"
import {
  getActiveBotGroupRuns,
  getBotGroupRunHistory,
  watchBotGroups,
} from "@/lib/bot-group-api"
import { completionFromStopReason } from "@/lib/turn-completion"
import type { BotGroup, BotGroupRun } from "@/lib/types"
import { readActiveSnapshots } from "@/components/bot-groups/bot-group-runner-worker"
import { useTabStore } from "@/stores/tab-store"
import { useConversationRuntimeStore } from "@/stores/conversation-runtime-store"
import { useProjectQueue } from "./project-chat"
import { useWorkbenchApps } from "./provider"

export type Activity = BotGroupRun["state"] | "idle"
export const isBusy = (activity: Activity) =>
  activity === "waiting" || activity === "running"

export function hasQueuedInputs(conn?: ConnectionState) {
  return !!conn?.agentInputs.some((input) =>
    ["waiting", "dispatching", "fallback_queued"].includes(input.status)
  )
}

function needsAnswer(conn: ConnectionState) {
  return (
    conn.pendingPermission ||
    conn.pendingQuestion ||
    conn.pendingAskQuestion ||
    conn.pendingChannelConfirmation ||
    conn.interactiveHtml.some((item) => item.wait_for_response)
  )
}

export function assistantActivity(conn?: ConnectionState): Activity {
  if (!conn) return "idle"
  if (needsAnswer(conn)) return "waiting"
  if (conn.status === "prompting" || hasQueuedInputs(conn)) return "running"
  if (conn.error || conn.loadError || conn.status === "error") return "failed"
  const result = completionFromStopReason(conn.liveMessage?.stopReason)
  return result === "interrupted" ? "failed" : (result ?? "idle")
}

function useLastOutcome(tabId: string): Activity {
  const id = useTabStore((s) => {
    const tab = s.rawTabs.find((item) => item.id === tabId)
    return tab?.runtimeConversationId ?? tab?.conversationId
  })
  const outcome = useConversationRuntimeStore((s) => {
    if (id == null) return
    const records = s.byConversationId.get(id)?.turnCompletions
    return records?.[records.length - 1]?.outcome
  })
  return outcome === "interrupted" ? "failed" : (outcome ?? "idle")
}

export function useAssistantStatus(tabId: string): Activity {
  const last = useLastOutcome(tabId)
  const queued = useProjectQueue(tabId)
  const store = useConnectionStore()
  const subscribe = useCallback(
    (listener: () => void) => store.subscribeKey(tabId, listener),
    [store, tabId]
  )
  const activity = useSyncExternalStore(
    subscribe,
    () => assistantActivity(store.getConnection(tabId)),
    () => "idle" as const
  )
  if (activity === "waiting" || activity === "failed") return activity
  if (queued) return "running"
  return activity === "idle" ? last : activity
}

// 项目助手邀请的 Bot 属于会话，与额外关联的协作群分别显示状态。
export function useAssistantSummary(tabId: string) {
  const { enabled } = useBotGroups()
  const conversation = useTabStore(
    (s) => s.rawTabs.find((tab) => tab.id === tabId)?.conversationId ?? null
  )
  const { room } = useConversationRoom(conversation, enabled)
  const bots = useGroupStatus(enabled && room ? room : undefined)
  const assistant = useAssistantStatus(tabId)
  return projectActivity(assistant, bots)
}

export function useLinkedGroup(id: string) {
  const { preferences } = useWorkbenchApps()
  const { enabled, groups } = useBotGroups()
  return enabled
    ? groups.find((group) => preferences.groupEntries[group.id] === id)
    : undefined
}

export async function activeRunsFor(group?: BotGroup) {
  if (!group) return []
  const active = await Promise.all(
    group.topics.map((topic) => getActiveBotGroupRuns(topic.id))
  )
  return active.flat().filter((run) => isBusy(run.state))
}

const RECHECK_MS = 4_000
async function groupActivity(group: BotGroup): Promise<Activity> {
  const active = await activeRunsFor(group)
  if (!active.length) {
    const history = await Promise.all(
      group.topics.map((topic) => getBotGroupRunHistory(topic.id))
    )
    const newest = history.flat().sort((a, b) => b.id - a.id)[0]
    return newest?.state ?? "idle"
  }
  if (active.some((run) => run.state === "waiting")) return "waiting"
  const snapshots = await readActiveSnapshots(active)
  const pending = Object.values(snapshots).some(
    (snapshot) =>
      snapshot.pending_permission ||
      snapshot.pending_question ||
      snapshot.pending_channel_confirmation ||
      snapshot.interactive_html?.some((item) => item.wait_for_response)
  )
  return pending ? "waiting" : "running"
}

// 空闲群只订阅变更。执行中的群补读审批状态，不为历史项目常驻轮询。
export function useGroupStatus(group?: BotGroup): Activity {
  const [value, set] = useState<{ group: BotGroup; activity: Activity }>()
  useEffect(() => {
    if (!group) return
    let closed = false,
      revision = 0,
      timer: number | undefined
    const read = async () => {
      const request = ++revision
      window.clearTimeout(timer)
      try {
        const activity = await groupActivity(group)
        if (closed || request !== revision) return
        set({ group, activity })
        if (isBusy(activity)) timer = window.setTimeout(read, RECHECK_MS)
      } catch {
        if (closed || request !== revision) return
        set({ group, activity: "failed" })
      }
    }
    const dispose = watchBotGroups("changed", read)
    return () => {
      closed = true
      window.clearTimeout(timer)
      dispose()
    }
  }, [group])
  return value && value.group === group ? value.activity : "idle"
}

export function projectActivity(assistant: Activity, group: Activity) {
  const priority: Activity[] = [
    "waiting",
    "running",
    "failed",
    "stopped",
    "completed",
  ]
  return priority.find((item) => item === assistant || item === group) ?? "idle"
}
