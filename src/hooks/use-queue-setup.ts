"use client"

import { useCallback, useEffect, useEffectEvent, useRef, useState } from "react"
import { onTransportReconnect } from "@/lib/platform"
import { reportSendEvent } from "@/lib/send-diagnostics"

const RECHECK_DELAYS_MS = [1_000, 4_000]
const SHOW_RETRY_MS = 3_000

export interface QueueActivity {
  stage:
    | "preparing"
    | "connecting"
    | "connectionFailed"
    | "confirmingModel"
    | "applyingSettings"
    | "modelUnavailable"
    | "agentUnavailable"
  canRetry: boolean
}

interface QueueSetupOptions {
  itemId?: string
  conversationId: number | null
  snapshotId: string | null
  stage: QueueActivity["stage"]
  recover: (immediate: boolean) => void | Promise<void>
}

function useSetupRecovery(options: QueueSetupOptions) {
  const { itemId, snapshotId, conversationId, stage } = options
  const pending = useRef<string | null>(null)
  const check = useEffectEvent(async (id: string, immediate: boolean) => {
    const key = snapshotId ?? id
    if (id !== itemId || pending.current === key) return
    pending.current = key
    try {
      await options.recover(immediate)
    } catch (error) {
      console.warn("[Queue] setup recovery failed", {
        conversationId,
        stage,
        errorType: error instanceof Error ? error.name : typeof error,
      })
    } finally {
      if (pending.current === key) pending.current = null
    }
  })

  // 同次提交的待发保护登记完成后立即核对快照，不等下一个定时器。
  useEffect(() => {
    if (!itemId) return
    let active = true
    queueMicrotask(() => {
      if (active) void check(itemId, true)
    })
    const resume = () => void check(itemId, false)
    const unsubscribe = onTransportReconnect(resume)
    window.addEventListener("online", resume)
    return () => {
      active = false
      unsubscribe?.()
      window.removeEventListener("online", resume)
    }
  }, [itemId, snapshotId])

  useEffect(() => {
    if (!itemId) return
    const timers = RECHECK_DELAYS_MS.map((delay) =>
      setTimeout(() => void check(itemId, false), delay)
    )
    return () => timers.forEach(clearTimeout)
  }, [itemId])
}

// 只恢复发送前的准备工作。提交消息仍由会话的唯一出队入口负责。
export function useQueueSetup(options: QueueSetupOptions) {
  useSetupRecovery(options)
  const { itemId, conversationId, stage } = options
  const [slowItemId, setSlowItemId] = useState<string>()
  useEffect(() => {
    if (!itemId || itemId === slowItemId) return
    const slow = setTimeout(() => {
      reportSendEvent("queue_stalled", conversationId ?? undefined)
      setSlowItemId(itemId)
    }, SHOW_RETRY_MS)
    return () => clearTimeout(slow)
  }, [conversationId, itemId, slowItemId])

  const reset = useCallback(() => setSlowItemId(undefined), [])
  const canRetry =
    itemId === slowItemId ||
    stage === "connectionFailed" ||
    stage === "modelUnavailable" ||
    stage === "agentUnavailable"
  return { activity: itemId ? { stage, canRetry } : undefined, reset }
}
