import { useEffect, useMemo, useState } from "react"
import { getConversationVerifications } from "@/lib/api"
import type { SideQuestionEntry } from "@/lib/side-question"

export function useConversationVerifications(
  conversationId: number | null,
  sessionId: string | null | undefined,
  entries: SideQuestionEntry[]
) {
  const scope = JSON.stringify([conversationId, sessionId])
  const [saved, setSaved] = useState<{
    scope: string
    entries: SideQuestionEntry[]
  } | null>(null)
  const latest = useMemo(
    () =>
      [...entries]
        .reverse()
        .find((entry) => entry.source && entry.status === "completed")?.id,
    [entries]
  )
  useEffect(() => {
    if (conversationId == null) return
    let active = true
    void getConversationVerifications(conversationId)
      .then((items) => {
        if (active) setSaved({ scope, entries: items })
      })
      .catch((error) => {
        if (active)
          console.warn("[selection-check] could not load saved checks", {
            conversationId,
            error,
          })
      })
    return () => {
      active = false
    }
  }, [conversationId, scope, latest])
  return useMemo(() => {
    const checks = new Map(
      (saved?.scope === scope ? saved.entries : []).map((entry) => [
        entry.id,
        entry,
      ])
    )
    for (const entry of entries) if (entry.source) checks.set(entry.id, entry)
    return [...checks.values()]
  }, [scope, saved, entries])
}
