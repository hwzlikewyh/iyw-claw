import { useRef } from "react"
import { useAcpEvent } from "@/contexts/acp-connections-context"

export function useNativePromptSuggestion(options: {
  connectionId: string | null
  sessionId: string | null
  enabled: boolean
  receive: (text: string) => void
}) {
  const last = useRef("")
  useAcpEvent((event) => {
    if (!options.enabled || event.connection_id !== options.connectionId) return
    if (event.type === "status_changed" && event.status === "prompting") {
      options.receive("")
      return
    }
    if (
      event.type !== "prompt_suggestion" ||
      event.session_id !== options.sessionId
    )
      return
    const identity = `${event.connection_id}:${event.session_id}:${event.seq}`
    if (last.current === identity) return
    last.current = identity
    options.receive(event.text?.trim() ?? "")
  })
}
