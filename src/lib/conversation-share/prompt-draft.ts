import { isAgentType, type AgentType } from "@/lib/types"
import { randomUUID } from "@/lib/utils"
import type { ShareRecord, ShareSnapshot } from "./types"
import { visibleUserText } from "./visible-text"
import { shareTextForComposer } from "./history-reference"

const PENDING_DRAFT = "iyw-claw:conversation-share:pending-draft"

export type SharedDraft = {
  id: string
  agentType: AgentType
  text: string
  title?: string
  created?: { conversationId: number; folderId: number }
}

function firstUserPrompt(snapshot: ShareSnapshot): string {
  for (const message of snapshot.messages) {
    if (message.role !== "user") continue
    const text = message.blocks
      .filter((block) => block.type === "text" && block.text?.trim())
      .map((block) => shareTextForComposer(visibleUserText(block.text ?? "")))
      .filter((text) => text.trim())
      .join("\n\n")
    if (text.trim()) return text
  }
  return ""
}

export function stageSharedConversation({
  snapshot,
  title,
}: ShareRecord): void {
  saveSharedPrompt({
    id: `new-share-${randomUUID()}`,
    agentType: isAgentType(snapshot.agentType) ? snapshot.agentType : "codex",
    text: firstUserPrompt(snapshot),
    title,
  })
}

export function saveSharedPrompt(draft: SharedDraft): void {
  sessionStorage.setItem(PENDING_DRAFT, JSON.stringify(draft))
}

export function pendingSharedPrompt(): SharedDraft | null {
  const raw = sessionStorage.getItem(PENDING_DRAFT)
  if (!raw) return null
  try {
    const draft = JSON.parse(raw)
    if (
      typeof draft?.id === "string" &&
      draft.id.startsWith("new-share-") &&
      isAgentType(draft.agentType) &&
      typeof draft.text === "string" &&
      (draft.created == null ||
        (Number.isSafeInteger(draft.created.conversationId) &&
          Number.isSafeInteger(draft.created.folderId)))
    ) {
      return draft
    }
  } catch {
    // 损坏的本地草稿不能阻塞其他工作台入口。
  }
  clearSharedPrompt()
  return null
}

export function clearSharedPrompt(): void {
  sessionStorage.removeItem(PENDING_DRAFT)
}
