export interface ReplyAnchor {
  messageId: string
  nativeId?: string
  promptId?: string
  fingerprint: string
  start: number
  end: number
}

export interface SideQuestionRequest {
  sessionId: string
  action: "capabilities" | "ask" | "cancel"
  requestId?: string
  question?: string
  note?: {
    question: string
    purpose: "discussion" | "verification"
    thread: string
    source?: ReplyAnchor
  }
}

export interface SideQuestionResult {
  history?: SideQuestionEntry[]
  saveFailed?: boolean
  supported?: boolean
  mode?: "native-context-only" | "native-read-only"
  response?: string
  cancelled?: boolean
  synthetic?: boolean
}

export interface SideQuestionEntry {
  saveFailed?: boolean
  source?: ReplyAnchor
  thread?: string
  purpose?: "verification" | "discussion"
  id: string
  question: string
  answer?: string
  error?: string
  status: "running" | "completed" | "cancelled" | "failed"
}

/** Exact leading command, not /btwhatever or an occurrence inside quoted prose. */
export function parseSideQuestion(text: string): string | null {
  const match = text.trimStart().match(/^\/btw(?:\s+([\s\S]*))?$/i)
  return match ? (match[1] ?? "").trim() : null
}
