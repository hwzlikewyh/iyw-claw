"use client"

import { useSearchParams } from "next/navigation"
import { ConversationManageDialog } from "@/components/conversations/conversation-manage-dialog"

function notifyHost(message: unknown) {
  const host = window as Window & {
    ipc?: { postMessage: (data: string) => void }
  }
  host.ipc?.postMessage(JSON.stringify(message))
}

export function NativeSessionManager() {
  const key = useSearchParams().get("view")
  return (
    <ConversationManageDialog
      open
      onOpenChange={(open) => {
        if (!open) notifyHost({ view: key, action: "close" })
      }}
      onOpenConversation={(row) =>
        notifyHost({
          view: key,
          action: "open",
          conversation: row,
        })
      }
    />
  )
}
