import { createContext, useContext, useEffect, useState } from "react"
import { toErrorMessage } from "@/lib/app-error"
import {
  getMemoryHistory,
  getMemoryReceipts,
  type MemoryRevisionEntry,
  type MemoryRecallReceipt,
} from "@/lib/user-memory-authority"

export const MemoryFeedbackContext = createContext({
  version: 0,
  refresh: () => {},
  reload: () => {},
})

interface Evidence {
  id: string
  history: MemoryRevisionEntry[]
  receipts: MemoryRecallReceipt[]
}

export function useMemoryEvidence(id: string) {
  const { version } = useContext(MemoryFeedbackContext)
  const [result, set] = useState<{
    id: string
    error: string
    data?: Evidence
  }>()
  const [attempt, retry] = useState(0)
  useEffect(() => {
    let live = true
    Promise.all([getMemoryHistory(id), getMemoryReceipts(id)])
      .then(([history, receipts]) => {
        if (live) set({ id, error: "", data: { id, history, receipts } })
      })
      .catch((reason) => {
        if (live) set({ id, error: toErrorMessage(reason) })
      })
    return () => {
      live = false
    }
  }, [id, version, attempt])
  return {
    ...(result?.id === id ? result : undefined),
    retry: () => {
      set(undefined)
      retry((v) => v + 1)
    },
  }
}

export function conversationLink(
  conversation: NonNullable<
    MemoryRevisionEntry["sources"][number]["conversation"]
  >
) {
  const params = new URLSearchParams(window.location.search)
  params.set("folderId", String(conversation.folderId))
  params.set("conversationId", String(conversation.id))
  params.set("agent", conversation.agentType)
  return "/workspace?" + params
}
