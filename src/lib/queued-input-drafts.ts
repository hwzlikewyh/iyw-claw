import type { QueuedMessage } from "@/hooks/use-message-queue"
import { getActiveRemoteConnectionId } from "@/lib/transport"
import type { AgentType, PromptInputBlock } from "@/lib/types"
import { randomUUID } from "@/lib/utils"

const DRAFT_PREFIX = "iyw-claw:queued-input-draft:v1:"
const INPUT_PREFIX = "agent-input-setup-"

export function queuedInputDraftKey(scope: {
  userId?: string | null
  orgCode?: string | null
  conversationId: number | null
  sessionId?: string
  agentType: AgentType
}) {
  if (!scope.userId || !scope.conversationId || !scope.sessionId) return null
  return (
    DRAFT_PREFIX +
    JSON.stringify([
      getActiveRemoteConnectionId(),
      scope.userId,
      scope.orgCode,
      scope.conversationId,
      scope.sessionId,
      scope.agentType,
    ])
  )
}

export function newQueuedInputId() {
  return INPUT_PREFIX + randomUUID()
}

export function isQueuedInputDraft(id: string) {
  return id.startsWith(INPUT_PREFIX)
}

function validBlock(block: PromptInputBlock) {
  switch (block?.type) {
    case "text":
      return typeof block.text === "string"
    case "image":
      return (
        typeof block.data === "string" && typeof block.mime_type === "string"
      )
    case "resource":
      return typeof block.uri === "string"
    case "resource_link":
      return typeof block.uri === "string" && typeof block.name === "string"
    default:
      return false
  }
}

function validDraft(item: QueuedMessage) {
  return (
    typeof item?.id === "string" &&
    isQueuedInputDraft(item.id) &&
    Number.isFinite(item.queuedAt) &&
    (item.modeId === null || typeof item.modeId === "string") &&
    typeof item.draft?.displayText === "string" &&
    Array.isArray(item.draft.blocks) &&
    item.draft.blocks.length > 0 &&
    item.draft.blocks.every(validBlock)
  )
}

/** 刷新后由用户确认重试，避免用重启后不同的模型或权限自动执行旧输入。 */
export function readQueuedDrafts(key: string): QueuedMessage[] {
  const raw = localStorage.getItem(key)
  if (!raw) return []
  const parsed: unknown = JSON.parse(raw)
  if (!Array.isArray(parsed)) return []
  const items = new Map<string, QueuedMessage>()
  for (const entry of parsed) {
    if (!validDraft(entry)) continue
    const { id, draft, modeId, queuedAt } = entry
    items.set(id, {
      id,
      draft: { blocks: draft.blocks, displayText: draft.displayText },
      modeId,
      queuedAt,
      delivery: "agent_input",
      inputDelivery: "queue",
      blocked: true,
    })
  }
  return [...items.values()]
}

// 出队到后台确认之间仍保留原 ID。新输入或重排不能覆盖尚未收到回执的消息。
export function saveQueuedDrafts(key: string, queue: QueuedMessage[]) {
  const pending = queue.filter((item) => isQueuedInputDraft(item.id))
  if (!pending.length) return
  const ids = new Set(pending.map((item) => item.id))
  const retained = readQueuedDrafts(key).filter((item) => !ids.has(item.id))
  localStorage.setItem(key, JSON.stringify([...retained, ...pending]))
}

export function removeQueuedDraft(key: string, id: string) {
  if (!isQueuedInputDraft(id)) return
  const remaining = readQueuedDrafts(key).filter((item) => item.id !== id)
  if (remaining.length) localStorage.setItem(key, JSON.stringify(remaining))
  else localStorage.removeItem(key)
}
