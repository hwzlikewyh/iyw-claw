import { getTransport, type Transport } from "./transport"
import type { ConfirmedConsumption } from "./types"
import {
  clearConversationConsumption,
  refreshHistoryConsumption,
} from "@/stores/conversation-runtime-store"
import {
  readConversationUsage,
  type ConversationUsageSnapshot,
} from "./conversation-usage-snapshot"
import { USAGE_RETRY_DELAYS_MS } from "./conversation-usage-retry"

const EVENT_SETTLE_MS = 250
const MIN_REFRESH_MS = 1_000
const PERSIST_SETTLE_MS = 1_500

type Listener = (snapshot: ConversationUsageSnapshot) => void
type Timer = ReturnType<typeof setTimeout>

interface Entry {
  transport: Transport
  conversationId: number
  listeners: Map<Listener, boolean>
  snapshot: ConversationUsageSnapshot | null
  pending: boolean
  dirty: boolean
  failed: boolean
  generation: number
  retryAttempt: number
  startedAt: number
  timer?: Timer
  settleTimer?: Timer
  cleanup: () => void
}

const entries = new WeakMap<Transport, Map<number, Entry>>()

function active(entry: Entry) {
  return entry.listeners.size > 0 && entry.transport === getTransport()
}

function schedule(entry: Entry, delay = EVENT_SETTLE_MS) {
  if (!active(entry) || document.hidden || entry.pending || entry.timer) return
  entry.timer = setTimeout(
    () => {
      entry.timer = undefined
      void refresh(entry)
    },
    Math.max(delay, entry.startedAt + MIN_REFRESH_MS - Date.now())
  )
}

function invalidate(entry: Entry, delay = EVENT_SETTLE_MS) {
  // 新用量信号抢占账单重试的退避等待，避免新回合被旧定时器拖延。
  if (entry.retryAttempt > 0) {
    clearTimeout(entry.timer)
    entry.timer = undefined
  }
  entry.dirty = true
  entry.retryAttempt = 0
  schedule(entry, delay)
}

function retry(entry: Entry) {
  if (entry.dirty || entry.retryAttempt >= USAGE_RETRY_DELAYS_MS.length) return
  entry.retryAttempt += 1
  entry.dirty = true
}

function publish(entry: Entry, snapshot: ConversationUsageSnapshot) {
  entry.snapshot = snapshot
  for (const listener of entry.listeners.keys()) listener(snapshot)
}

function current(entry: Entry, generation: number) {
  return active(entry) && !document.hidden && entry.generation === generation
}

function needsSettlement(points?: ConfirmedConsumption | null) {
  if (!points?.amount) return false
  const statuses = Object.keys(points.settlement_statuses ?? {})
  return (
    points.charged_points == null ||
    statuses.length === 0 ||
    statuses.some(
      (status) =>
        ![
          "charged",
          "settled_without_debit",
          "revoked",
          "disabled",
          "identity_missing",
          "unsupported_currency",
          "not_billable",
        ].includes(status)
    )
  )
}

function receive(
  entry: Entry,
  snapshot: ConversationUsageSnapshot,
  generation: number
) {
  if (!current(entry, generation)) return
  publish(entry, snapshot)
  if (snapshot.ledgerExpected && !snapshot.backendConsumption) retry(entry)
  const usage = snapshot.stats?.total_usage
  if (
    [
      snapshot.stats?.confirmed_consumption ?? usage?.confirmed_points,
      snapshot.turnUsage?.confirmed_points,
      snapshot.backendConsumption?.session,
    ].some(
      (points) =>
        points?.state === "pending" ||
        points?.state === "partial" ||
        needsSettlement(points)
    )
  )
    retry(entry)
  if (!snapshot.turnUsage && [...entry.listeners.values()].some(Boolean))
    retry(entry)
  entry.failed = false
}

function failed(entry: Entry, error: unknown) {
  if (!entry.failed && active(entry)) {
    console.warn("[conversation-usage] refresh failed", {
      conversationId: entry.conversationId,
      error,
    })
  }
  retry(entry)
  entry.failed = true
}

async function refresh(entry: Entry) {
  if (!active(entry) || document.hidden || !entry.dirty || entry.pending) return
  entry.dirty = false
  entry.pending = true
  entry.startedAt = Date.now()
  const generation = entry.generation
  try {
    const snapshot = await readConversationUsage(
      entry.transport,
      {
        conversationId: entry.conversationId,
        includeTurn: [...entry.listeners.values()].some(Boolean),
        onConfirmed: refreshHistoryConsumption,
      },
      () => current(entry, generation)
    )
    receive(entry, snapshot, generation)
  } catch (error) {
    if (current(entry, generation)) failed(entry, error)
  } finally {
    entry.pending = false
    if (entry.dirty)
      schedule(
        entry,
        USAGE_RETRY_DELAYS_MS[entry.retryAttempt - 1] ?? EVENT_SETTLE_MS
      )
    release(entry)
  }
}

function release(entry: Entry) {
  if (entry.listeners.size > 0) return
  clearTimeout(entry.timer)
  clearTimeout(entry.settleTimer)
  entry.timer = undefined
  entry.settleTimer = undefined
  entry.cleanup()
  entry.cleanup = () => {}
  entry.snapshot = null
  entry.generation += 1
  if (!entry.pending) entries.get(entry.transport)?.delete(entry.conversationId)
}

function listen(entry: Entry) {
  const visible = () => {
    if (document.hidden) {
      clearTimeout(entry.timer)
      entry.timer = undefined
    } else invalidate(entry)
  }
  document.addEventListener("visibilitychange", visible)
  const disconnect = entry.transport.onReconnect?.(() => invalidate(entry))
  entry.cleanup = () => {
    document.removeEventListener("visibilitychange", visible)
    disconnect?.()
  }
}

export function subscribeConversationUsage(
  conversationId: number,
  listener: Listener,
  includeTurn = false
): () => void {
  const transport = getTransport()
  let byConversation = entries.get(transport)
  if (!byConversation) entries.set(transport, (byConversation = new Map()))
  let entry = byConversation.get(conversationId)
  if (!entry) {
    entry = createEntry(transport, conversationId)
    byConversation.set(conversationId, entry)
  }
  const target = entry
  const first = target.listeners.size === 0
  const needsTurn = includeTurn && ![...target.listeners.values()].some(Boolean)
  target.listeners.set(listener, includeTurn)
  if (first) {
    listen(target)
    invalidate(target)
  } else if (needsTurn) {
    invalidate(target)
  } else if (target.snapshot) {
    queueMicrotask(() => {
      if (target.listeners.has(listener) && target.snapshot)
        listener(target.snapshot)
    })
  }
  return () => {
    target.listeners.delete(listener)
    release(target)
  }
}

function createEntry(transport: Transport, conversationId: number): Entry {
  return {
    transport,
    conversationId,
    listeners: new Map(),
    snapshot: null,
    pending: false,
    dirty: true,
    failed: false,
    generation: 0,
    retryAttempt: 0,
    startedAt: 0,
    cleanup: () => {},
  }
}

export function invalidateConversationUsage(
  conversationId: number,
  options: { settled: boolean; reset: boolean }
) {
  const entry = entries.get(getTransport())?.get(conversationId)
  if (!entry) return
  if (options.reset) {
    entry.generation += 1
    entry.snapshot = null
    clearTimeout(entry.settleTimer)
    entry.settleTimer = undefined
  }
  invalidate(entry)
  if (!options.settled) return
  // 原生日志可能晚于回合终态落盘，只追加一次补读，不恢复周期轮询。
  clearTimeout(entry.settleTimer)
  entry.settleTimer = setTimeout(() => {
    entry.settleTimer = undefined
    invalidate(entry)
  }, PERSIST_SETTLE_MS)
}

export function resetActiveConversationUsage() {
  clearConversationConsumption()
  for (const entry of entries.get(getTransport())?.values() ?? []) {
    entry.generation += 1
    clearTimeout(entry.settleTimer)
    entry.settleTimer = undefined
    publish(entry, {
      externalId: entry.snapshot?.externalId ?? null,
      stats: null,
      turnUsage: null,
      inFlightUserTurnId: null,
      backendConsumption: null,
    })
    invalidate(entry)
  }
}
