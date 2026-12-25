"use client"

import { useCallback, useEffect, useRef, useState } from "react"
import {
  isQueuedInputDraft,
  readQueuedDrafts,
  removeQueuedDraft,
  saveQueuedDrafts,
} from "@/lib/queued-input-drafts"
import type { InputDelivery, PromptDraft } from "@/lib/types"
import { randomUUID } from "@/lib/utils"

export interface QueuedMessage {
  id: string
  draft: PromptDraft
  modeId: string | null
  delivery: "prompt" | "agent_input"
  inputDelivery?: InputDelivery
  queuedAt: number
  /** A failed host preflight remains editable but is not auto-flushed again
   * until the user edits or reorders it. */
  blocked?: boolean
}

export interface EnqueueOptions {
  blocked?: boolean
}

export interface UseMessageQueueReturn {
  queue: QueuedMessage[]
  enqueue: (
    draft: PromptDraft,
    modeId: string | null,
    options?: EnqueueOptions
  ) => void
  moveToFront: (id: string) => boolean
  contains: (id: string) => boolean
  enqueueAgentInput: (
    id: string,
    draft: PromptDraft,
    modeId: string | null,
    inputDelivery?: InputDelivery
  ) => void
  /**
   * Put a draft back at the FRONT of the queue. Used when an auto-flushed item
   * was dequeued, sent, and bounced (TurnBusyError): it must return to the head
   * so it retries before items that were already behind it (FIFO preserved).
   */
  requeueFront: (draft: PromptDraft, modeId: string | null) => void
  requeueItemFront: (item: QueuedMessage) => void
  dequeue: () => QueuedMessage | undefined
  remove: (id: string) => void
  reorder: (items: QueuedMessage[]) => void
  updateItem: (id: string, draft: PromptDraft) => void
  /**
   * The queue length, read SYNCHRONOUSLY from the authoritative ref — it
   * reflects the same-tick result of an enqueue/requeue/dequeue, before React
   * commits the next render. Callers gating on "is the queue non-empty right
   * now" (the fork-send guard, the direct-send routing) must use this rather
   * than `queue.length` (which lags a render).
   */
  getQueueLength: () => number
  editingItemId: string | null
  startEditing: (id: string) => void
  cancelEditing: () => void
}

export function useMessageQueue(
  draftKey: string | null = null,
  onStorageError?: () => void
): UseMessageQueueReturn {
  const [queue, setQueue] = useState<QueuedMessage[]>([])
  const [editingItemId, setEditingItemId] = useState<string | null>(null)
  // Authoritative copy of the queue, updated SYNCHRONOUSLY by every mutation
  // (before the React state commit). Reads that must observe the same-tick
  // result of a mutation — the fork-send guard and the direct-send queue
  // routing — go through this ref / `getQueueLength`, NOT the `queue` state
  // (which lags until React commits) and NOT a passive-effect-synced mirror
  // (which lags a full render). Without this, a bounce that re-queues a draft
  // leaves a window where the guard still sees an empty queue.
  const queueRef = useRef<QueuedMessage[]>(queue)

  // Update the authoritative ref first, then schedule the render. A plain value
  // (not a functional updater) is correct because `queueRef.current` is always
  // the latest committed value.
  const commit = useCallback((next: QueuedMessage[]) => {
    queueRef.current = next
    setQueue(next)
  }, [])

  const scope = useRef<string | null>(null)
  useEffect(() => {
    if (scope.current === draftKey) return
    scope.current = draftKey
    const current = queueRef.current.filter(
      (item) => !isQueuedInputDraft(item.id)
    )
    try {
      commit([...(draftKey ? readQueuedDrafts(draftKey) : []), ...current])
    } catch {
      commit(current)
      onStorageError?.()
    }
    setEditingItemId((id) => (id && isQueuedInputDraft(id) ? null : id))
  }, [commit, draftKey, onStorageError])

  const commitOrder = useCallback(
    (next: QueuedMessage[]) => {
      try {
        if (draftKey) saveQueuedDrafts(draftKey, next)
      } catch {
        onStorageError?.()
        return false
      }
      commit(next)
      return true
    },
    [commit, draftKey, onStorageError]
  )

  const enqueue = useCallback(
    (draft: PromptDraft, modeId: string | null, options?: EnqueueOptions) => {
      commit([
        ...queueRef.current,
        {
          id: randomUUID(),
          draft,
          modeId,
          delivery: "prompt",
          queuedAt: Date.now(),
          blocked: options?.blocked,
        },
      ])
    },
    [commit]
  )

  const enqueueAgentInput = useCallback(
    (
      id: string,
      draft: PromptDraft,
      modeId: string | null,
      inputDelivery?: InputDelivery
    ) => {
      const next: QueuedMessage[] = [
        ...queueRef.current,
        {
          id,
          draft,
          modeId,
          delivery: "agent_input",
          inputDelivery,
          queuedAt: Date.now(),
        },
      ]
      if (draftKey && isQueuedInputDraft(id)) saveQueuedDrafts(draftKey, next)
      commit(next)
    },
    [commit, draftKey]
  )

  const moveToFront = useCallback(
    (id: string) => {
      const current = queueRef.current
      const index = current.findIndex((item) => item.id === id)
      if (index < 0 || current[index].blocked || editingItemId === id)
        return false
      if (index === 0) return true
      return commitOrder([
        current[index],
        ...current.slice(0, index),
        ...current.slice(index + 1),
      ])
    },
    [commitOrder, editingItemId]
  )

  const requeueFront = useCallback(
    (draft: PromptDraft, modeId: string | null) => {
      commit([
        {
          id: randomUUID(),
          draft,
          modeId,
          delivery: "prompt",
          queuedAt: Date.now(),
        },
        ...queueRef.current,
      ])
    },
    [commit]
  )

  const requeueItemFront = useCallback(
    (item: QueuedMessage) => {
      if (isQueuedInputDraft(item.id) && scope.current !== draftKey) return
      commit([item, ...queueRef.current])
    },
    [commit, draftKey]
  )

  const dequeue = useCallback((): QueuedMessage | undefined => {
    const current = queueRef.current
    if (current.length === 0) return undefined
    commit(current.slice(1))
    return current[0]
  }, [commit])

  const remove = useCallback(
    (id: string) => {
      try {
        if (draftKey) removeQueuedDraft(draftKey, id)
      } catch {
        onStorageError?.()
      }
      if (editingItemId === id) {
        setEditingItemId(null)
      }
      commit(queueRef.current.filter((item) => item.id !== id))
    },
    [commit, draftKey, editingItemId, onStorageError]
  )

  const reorder = useCallback(
    (items: QueuedMessage[]) => {
      // Apply a reorder ONLY if it is a true permutation of the live queue, and
      // rebuild it from the AUTHORITATIVE items rather than the caller's
      // (possibly stale) objects. A drag emission carries the queue order from
      // the render it began in; if the live queue changed since (dequeue /
      // requeue / remove / updateItem), the dragged array is stale. Reject any
      // length mismatch, unknown id, or repeated id (e.g. `[A, A]` would
      // otherwise drop `B` and duplicate `A`); commit the current item objects
      // in the requested order so a concurrent `updateItem` isn't clobbered.
      const current = queueRef.current
      if (items.length !== current.length) return
      const byId = new Map(current.map((item) => [item.id, item]))
      const seen = new Set<string>()
      const next: QueuedMessage[] = []
      for (const item of items) {
        const authoritative = byId.get(item.id)
        if (!authoritative || seen.has(item.id)) return
        seen.add(item.id)
        next.push(authoritative)
      }
      commitOrder(next)
    },
    [commitOrder]
  )

  const updateItem = useCallback(
    (id: string, draft: PromptDraft) => {
      const next = queueRef.current.map((item) =>
        item.id === id ? { ...item, draft, blocked: false } : item
      )
      if (draftKey && isQueuedInputDraft(id) && editingItemId === id)
        saveQueuedDrafts(draftKey, next)
      commit(next)
      setEditingItemId(null)
    },
    [commit, draftKey, editingItemId]
  )

  const getQueueLength = useCallback(() => queueRef.current.length, [])
  const contains = useCallback(
    (id: string) => queueRef.current.some((item) => item.id === id),
    []
  )

  const startEditing = useCallback((id: string) => {
    setEditingItemId(id)
  }, [])

  const cancelEditing = useCallback(() => {
    setEditingItemId(null)
  }, [])

  return {
    queue,
    enqueue,
    moveToFront,
    contains,
    enqueueAgentInput,
    requeueFront,
    requeueItemFront,
    dequeue,
    remove,
    reorder,
    updateItem,
    getQueueLength,
    editingItemId,
    startEditing,
    cancelEditing,
  }
}
