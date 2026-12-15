"use client"

import { useCallback, useEffect, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { toErrorMessage } from "@/lib/app-error"
import { randomUUID } from "@/lib/utils"
import {
  startBotGroupRun,
  watchBotGroups,
  stopBotGroupRun,
  type BotGroupRequest,
} from "@/lib/bot-group-api"
import type { LiveSessionSnapshot } from "@/lib/types"
import { interactionControls } from "./bot-group-runner-control"
import { readActiveSnapshots, readTopic } from "./bot-group-runner-worker"

const ACTIVE_REFRESH_MS = 1000
const RECONCILE_MS = 10000
type TopicState = Awaited<ReturnType<typeof readTopic>>

// 仅在当前话题挂载期间订阅。执行、接力、恢复均由持有数据库执行锁的宿主负责。
function useTopicState(topicId: number | null) {
  const [snapshot, setSnapshot] = useState<{
    id: number
    data: TopicState
  } | null>(null)
  const state = snapshot?.id === topicId ? snapshot.data : null
  const [error, setError] = useState<string | null>(null)
  const version = useRef(0)
  const refresh = useCallback(async () => {
    if (topicId == null) return
    const current = ++version.current
    try {
      const next = await readTopic(topicId)
      if (current !== version.current) return
      setSnapshot({ id: topicId, data: next })
      setError(null)
    } catch (cause) {
      if (current === version.current) setError(toErrorMessage(cause))
    }
  }, [topicId])
  const running = !!state?.activeRuns.length
  useEffect(() => {
    if (topicId == null) return
    const dispose = watchBotGroups("changed", refresh)
    window.addEventListener("focus", refresh)
    return () => {
      dispose()
      window.removeEventListener("focus", refresh)
    }
  }, [refresh, topicId])
  useEffect(() => {
    if (topicId == null || (!running && !error)) return
    const timer = window.setInterval(refresh, RECONCILE_MS)
    return () => window.clearInterval(timer)
  }, [running, error, refresh, topicId])
  return { state, refresh, error }
}

function useLiveSnapshots(state: TopicState | null) {
  const [snapshots, setSnapshots] = useState<
    Record<number, LiveSessionSnapshot>
  >({})
  useEffect(() => {
    const runs = state?.activeRuns
    if (!runs?.length) return
    let closed = false
    let timer: number | undefined
    const read = async () => {
      try {
        const next = await readActiveSnapshots(runs)
        if (!closed) setSnapshots(next)
      } catch {
        // 连接在读取期间结束时，由宿主的状态事件刷新消息和运行结果。
      } finally {
        if (!closed) timer = window.setTimeout(read, ACTIVE_REFRESH_MS)
      }
    }
    void read()
    return () => {
      closed = true
      window.clearTimeout(timer)
    }
  }, [state])
  return snapshots
}

export function useBotGroupRunner(topicId: number | null) {
  const t = useTranslations("BotGroups")
  const { state, error, refresh } = useTopicState(topicId)
  const snapshots = useLiveSnapshots(state)
  const submitting = useRef(false)
  const [actionError, setActionError] = useState<string | null>(null)
  const [sending, setSending] = useState(false)
  const activeRuns = state?.activeRuns ?? []
  const start = async (draft: BotGroupRequest) => {
    if (!topicId || submitting.current || !state || activeRuns.length)
      return false
    submitting.current = true
    setSending(true)
    setActionError(null)
    try {
      await startBotGroupRun({
        topicId,
        ...draft,
        clientMessageId: `bot-user-${randomUUID()}`,
      })
      await refresh()
      return true
    } catch (cause) {
      const reason = toErrorMessage(cause)
      const messages = {
        BOT_REPLAY_SCHEDULED: t("retryScheduled"),
        BOT_REPLAY_MEMBER_CHANGED: t("replayFailed"),
        BOT_ROUNDS_MEMBERS: t("roundMembers"),
        BOT_ROUNDS_MENTION: t("roundMembers"),
        BOT_ROUNDS_LIMIT: t("roundLimit"),
      }
      setActionError(
        Object.entries(messages).find(([code]) => reason.includes(code))?.[1] ??
          reason
      )
      return false
    } finally {
      submitting.current = false
      setSending(false)
    }
  }
  const replay = (
    rootId: number,
    options?: { content?: string; conversationId?: number }
  ) =>
    start({
      replayFrom: rootId,
      conversationId: options?.conversationId,
      content: options?.content ?? "",
      preferences: [],
      attachments: [],
    })
  const stop = async (runId: number) => {
    if (!activeRuns.some((run) => run.id === runId)) return
    setActionError(null)
    try {
      await stopBotGroupRun(runId)
      await refresh()
    } catch (cause) {
      setActionError(toErrorMessage(cause))
    }
  }
  return {
    messages: state?.messages ?? [],
    loading: !state && !error,
    ready: !!state,
    activeRuns,
    historyRuns: state?.historyRuns ?? [],
    snapshots,
    error: actionError ?? error,
    replay,
    sending,
    start,
    stop,
    setError: setActionError,
    ...interactionControls({
      activeRuns,
      onRefresh: refresh,
      onError: setActionError,
    }),
  }
}
