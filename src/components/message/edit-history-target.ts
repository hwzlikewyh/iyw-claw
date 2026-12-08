import { getFolderConversation, type ForkTarget } from "@/lib/api"
import type { MessageTurn } from "@/lib/types"

export function promptText(turn: MessageTurn) {
  return turn.blocks
    .flatMap((block) => (block.type === "text" ? [block.text] : []))
    .join("\n")
}

interface EditHistoryInput {
  conversationId: number
  sessionId: string
  turn: MessageTurn
  reply?: MessageTurn
  unavailable: string
}

function locateUser(turns: MessageTurn[], input: EditHistoryInput) {
  const { turn, reply } = input
  const exact = turns.find(
    (user) =>
      user.role === "user" &&
      (user.id === turn.id ||
        (turn.fork_message_id && user.fork_message_id === turn.fork_message_id))
  )
  if (exact) return exact
  if (!reply || reply.role !== "assistant") return
  // 原生助手游标锁定这一轮；只接受其紧邻的上一条用户消息。
  if (reply.fork_message_id) {
    const index = turns.findIndex(
      (saved) =>
        saved.role === "assistant" &&
        saved.fork_message_id === reply.fork_message_id
    )
    const previous = turns[index - 1]
    if (previous?.role === "user") return previous
  }
  // 旧星河的用户行没有原生 ID 时，以本轮已完成助手回复核对位置。
  // 同文且无法确定唯一回复时保留草稿，等待历史可用。
  if (
    !reply.completed_at ||
    !turn.blocks.every((block) => block.type === "text")
  )
    return
  const start = Date.parse(turn.timestamp)
  const end = Date.parse(reply.completed_at)
  const answer = promptText(reply)
  if (!answer) return
  const matches = turns.filter((saved, index) => {
    const response = turns[index + 1]
    return (
      saved.role === "user" &&
      Date.parse(saved.timestamp) >= start &&
      saved.blocks.every((block) => block.type === "text") &&
      promptText(saved) === promptText(turn) &&
      response?.role === "assistant" &&
      Date.parse(response.completed_at ?? response.timestamp) <= end &&
      promptText(response) === answer
    )
  })
  if (matches.length === 1) return matches[0]
}

export async function resolveEditHistory(input: EditHistoryInput): Promise<{
  target: ForkTarget
  turnId: string
  originalText: string
}> {
  let before: number | undefined
  const turns: MessageTurn[] = []
  for (;;) {
    const page = await getFolderConversation(input.conversationId, before, true)
    if (
      page.summary.external_id !== input.sessionId ||
      (before !== undefined && page.history_start >= before)
    )
      break
    turns.unshift(...page.turns)
    // 跨页时完整读取本轮的时间区间再判断唯一性。
    const coversRound =
      !page.history_start ||
      Date.parse(turns[0]?.timestamp ?? "") < Date.parse(input.turn.timestamp)
    const saved = locateUser(
      turns,
      coversRound ? input : { ...input, reply: undefined }
    )
    if (
      saved &&
      promptText(saved) === promptText(input.turn) &&
      saved.blocks.every(
        (block) => block.type === "text" || block.type === "image"
      ) &&
      saved.blocks.filter((block) => block.type === "image").length ===
        input.turn.blocks.filter((block) => block.type === "image").length &&
      (page.summary.agent_type !== "claude_code" || saved.fork_message_id)
    ) {
      return {
        target: {
          sessionId: input.sessionId,
          messageId: saved.fork_message_id ?? saved.id,
        },
        turnId: saved.id,
        originalText: promptText(saved),
      }
    }
    if (!page.history_start || coversRound) break
    before = page.history_start
  }
  throw new Error(input.unavailable)
}
