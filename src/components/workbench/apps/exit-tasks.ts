import type { ConnectionStoreApi } from "@/contexts/acp-connections-context"
import {
  getConversationBotGroup,
  listBotGroups,
  stopBotGroupRun,
} from "@/lib/bot-group-api"
import { brandVisible } from "@/lib/brand-visibility"
import { useTabStore } from "@/stores/tab-store"
import {
  activeRunsFor,
  assistantActivity,
  hasQueuedInputs,
  isBusy,
} from "./task-status"

const STOP_TIMEOUT_MS = 10_000
type ExitState = {
  tabId: string
  store: ConnectionStoreApi
  groupId?: number
  current: () => boolean
  queued: () => boolean
  cancel: (tabId: string) => Promise<void>
}
export type ExitTasks = {
  runs: { id: number; topicId: number }[]
  assistant?: string
  blocked: boolean
}

function assistantTurn(state: ExitState) {
  const conn = state.store.getConnection(state.tabId)
  if (!conn || !isBusy(assistantActivity(conn))) return
  return JSON.stringify([
    conn.connectionId,
    conn.activity?.snapshot.turn_generation,
    conn.liveMessage?.id,
  ])
}

async function botTasks(state: ExitState) {
  if (!brandVisible("bot-groups")) return []
  const id = useTabStore
    .getState()
    .rawTabs.find((tab) => tab.id === state.tabId)?.conversationId
  const [room, groups] = await Promise.all([
    id ? getConversationBotGroup(id) : null,
    state.groupId ? listBotGroups() : [],
  ])
  if (!state.current()) return []
  const linked = groups.find(
    (group) => group.id === state.groupId && !group.conversationId
  )
  const active = await Promise.all([
    activeRunsFor(room && room.conversationId === id ? room : undefined),
    activeRunsFor(linked),
  ])
  return active.flat().map(({ id, topicId }) => ({ id, topicId }))
}

export async function inspectTasks(state: ExitState): Promise<ExitTasks> {
  const runs = await botTasks(state)
  const conn = state.store.getConnection(state.tabId)
  const assistant = assistantTurn(state)
  const blocked =
    state.queued() ||
    hasQueuedInputs(conn) ||
    !!((assistant || runs.length) && conn?.isViewer)
  return { runs, assistant, blocked }
}

export function needsConfirmation(tasks: ExitTasks) {
  return tasks.blocked || !!tasks.assistant || tasks.runs.length > 0
}

function awaitStopped(state: ExitState, turn: string) {
  return new Promise<void>((resolve) => {
    const done = () => {
      clearTimeout(timeout)
      unsubscribe()
      resolve()
    }
    const check = () => {
      if (!state.current() || assistantTurn(state) !== turn) done()
    }
    const timeout = window.setTimeout(done, STOP_TIMEOUT_MS)
    const unsubscribe = state.store.subscribeKey(state.tabId, check)
    check()
  })
}

// 只停止用户确认时的轮次。等宿主同步停止结果，再次检查排队输入或新到达的任务。
export async function stopConfirmedTasks(
  state: ExitState,
  confirmed: ExitTasks
) {
  if (!state.current() || confirmed.blocked) return
  const latest = await inspectTasks(state)
  if (!state.current() || latest.blocked) return
  const runs = latest.runs.filter((run) =>
    confirmed.runs.some(
      (prior) => prior.id === run.id && prior.topicId === run.topicId
    )
  )
  if (brandVisible("bot-groups"))
    await Promise.all(runs.map(({ id }) => stopBotGroupRun(id)))
  if (!state.current() || !confirmed.assistant || state.queued()) return
  const conn = state.store.getConnection(state.tabId)
  if (
    conn?.isViewer ||
    hasQueuedInputs(conn) ||
    assistantTurn(state) !== confirmed.assistant
  )
    return
  await state.cancel(state.tabId)
  await awaitStopped(state, confirmed.assistant)
}
