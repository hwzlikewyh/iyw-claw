"use client"

import { useCallback, useRef, useState } from "react"
import type { QueuedMessage } from "@/hooks/use-message-queue"
import { submitAgentInput } from "@/lib/api"
import { waitForSendPreflight } from "@/lib/send-preflight"

// 发件箱事件可能早于命令返回。两者任一确认收件即可释放队首，无需等待模型回复。
export function useQueuedInputSubmission() {
  const [pending, setPending] = useState<QueuedMessage | null>(null)
  const receipt = useRef<{ id: string; accept: () => void } | null>(null)

  const confirm = useCallback((id: string) => {
    if (receipt.current?.id === id) receipt.current.accept()
  }, [])

  const submit = useCallback(
    async (
      connectionId: string,
      conversationId: number,
      item: QueuedMessage
    ) => {
      const event = new Promise<null>((resolve) => {
        receipt.current = { id: item.id, accept: () => resolve(null) }
      })
      setPending(item)
      try {
        const request = submitAgentInput(
          connectionId,
          conversationId,
          item.id,
          {
            blocks: item.draft.blocks,
            display_text: item.draft.displayText,
            mode_id: item.modeId,
            delivery: item.inputDelivery ?? "smart",
          }
        )
        return await waitForSendPreflight(
          Promise.race([request, event]),
          "queue_stalled"
        )
      } finally {
        if (receipt.current?.id === item.id) {
          receipt.current = null
          setPending(null)
        }
      }
    },
    []
  )

  return { pending, confirm, submit }
}
