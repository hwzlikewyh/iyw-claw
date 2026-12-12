import { getAgentModeState } from "@/lib/agent-modes"
import { automaticAgentMode as otherAgentMode } from "@/lib/automatic-agent-mode"
import type { AgentType } from "@/lib/types"

export function automaticAgentMode(agent: AgentType, saved?: string | null) {
  let mode: string
  switch (agent) {
    case "codex":
      mode = saved === "read-only" ? saved : "agent"
      break
    case "claude_code":
    case "code_buddy":
    case "grok":
      mode =
        saved === "plan" || (agent === "claude_code" && saved === "dontAsk")
          ? saved
          : "default"
      break
    case "gemini":
      mode = "default"
      break
    default:
      return otherAgentMode(agent)
  }
  return (
    getAgentModeState(agent).available_modes.find((item) => item.id === mode) ??
    null
  )
}
