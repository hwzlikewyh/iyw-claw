import type { DbConversationDetail, MessageTurn, TurnUsage } from "@/lib/types"
import { addUsagePoints } from "@/lib/usage-points"
import { mergeConfirmedPoints } from "@/lib/point-decimal"
import { sumTurnDurations } from "@/lib/turn-duration"

export interface TurnMetadataPatch {
  index: number
  fork_message_id?: string | null
  usage?: TurnUsage | null
  duration_ms?: number | null
  model?: string | null
  completed_at?: string | null
}

export function resolveForkMessageId(
  local: MessageTurn,
  parsed: MessageTurn[]
) {
  let text = ""
  for (const block of local.blocks) {
    if (block.type === "tool_use" || block.type === "tool_result") text = ""
    else if (block.type === "text") text += block.text
  }
  text = text.trim()
  if (!text) return undefined
  const startedAt = Date.parse(local.timestamp)
  const completedAt = Date.parse(local.completed_at ?? "")
  const matches = parsed.filter((turn) => {
    if (!turn.fork_message_id) return false
    const nativeCompletedAt = Date.parse(turn.completed_at ?? "")
    if (!(nativeCompletedAt >= startedAt && nativeCompletedAt <= completedAt))
      return false
    const ending = turn.blocks
      .filter((block) => block.type === "text")
      .map((block) => block.text)
      .join("")
      .trim()
    return ending === text
  })
  // 用正文确认唯一终点，不能把耗时统计的按数量对齐直接当成消息身份。
  return matches.length === 1 ? matches[0].fork_message_id : undefined
}

function mergeUsage(current: TurnUsage | null | undefined, extra: TurnUsage) {
  if (!current) return { ...extra }
  return {
    estimated_points: addUsagePoints(current, extra),
    confirmed_points: mergeConfirmedPoints(
      current.confirmed_points,
      extra.confirmed_points
    ),
    input_tokens: current.input_tokens + extra.input_tokens,
    output_tokens: current.output_tokens + extra.output_tokens,
    cache_creation_input_tokens:
      current.cache_creation_input_tokens + extra.cache_creation_input_tokens,
    cache_read_input_tokens:
      current.cache_read_input_tokens + extra.cache_read_input_tokens,
  }
}

// 一个用户输入可触发多次模型调用，流式展示和历史落盘拆分的助手片段数不一定相同。
function replyGroups(turns: MessageTurn[], skip = 0) {
  const groups: number[][] = []
  let group: number[] = []
  turns.forEach((turn, index) => {
    if (turn.role === "user") group = []
    if (turn.role !== "assistant") return
    if (skip > 0) {
      skip -= 1
      return
    }
    if (!group.length) groups.push(group)
    group.push(index)
  })
  return groups
}

function groupedPatches(
  local: MessageTurn[],
  parsed: DbConversationDetail,
  options: {
    baseline: number
    replies: number[][]
    identities: Map<number, string>
  }
) {
  const { baseline, replies, identities } = options
  const before = parsed.history_assistant_turns_before ?? 0
  const history = replyGroups(parsed.turns, baseline - before)
  const used = new Set<number[]>()
  return replies.flatMap((targets, position) => {
    const last = targets[targets.length - 1]
    const id = local[last].fork_message_id ?? identities.get(last)
    // 分页或历史尚未落齐时，仅用明确的原生消息关联，避免把旧轮消费挪到当前回复。
    const indices = id
      ? history.find((group) =>
          group.some((i) => parsed.turns[i].fork_message_id === id)
        )
      : before <= baseline && replies.length === history.length
        ? history[position]
        : undefined
    if (!indices || used.has(indices)) return []
    used.add(indices)
    const turns = indices.map((index) => parsed.turns[index])
    return computeTurnMetadataPatches({
      localAssistantIndices: targets.slice(-turns.length),
      parsedAssistantTurns: turns,
      persistedAssistantCount: 0,
    })
  })
}

export function replyMetadataPatches(
  local: MessageTurn[],
  parsed: DbConversationDetail,
  baseline: number
) {
  const replies = replyGroups(local)
  const assistants = parsed.turns.filter((turn) => turn.role === "assistant")
  const identities = new Map<number, string>()
  for (const index of replies.flat()) {
    const id = resolveForkMessageId(local[index], assistants)
    if (id) identities.set(index, id)
  }
  const agent = parsed.summary.agent_type
  const patches =
    agent === "claude_code" || agent === "codex"
      ? groupedPatches(local, parsed, { baseline, replies, identities })
      : computeTurnMetadataPatches({
          localAssistantIndices: replies.flat(),
          parsedAssistantTurns: assistants,
          persistedAssistantCount: baseline,
          parsedAssistantTurnsBefore: parsed.history_assistant_turns_before,
        })
  for (const [index, id] of identities) {
    const patch = patches.find((row) => row.index === index)
    if (patch) patch.fork_message_id = id
    else patches.push({ index, fork_message_id: id })
  }
  const prompts = new Map(
    parsed.turns
      .filter((turn) => turn.role === "user" && turn.model)
      .map((turn) => [turn.id, turn.model])
  )
  local.forEach((turn, index) => {
    const model = turn.role === "user" && !turn.model && prompts.get(turn.id)
    if (model) patches.push({ index, model })
  })
  const last = new Set(replies[replies.length - 1])
  const bills = patches
    .filter((patch) => last.has(patch.index))
    .map((patch) => patch.usage?.confirmed_points)
    .filter((bill) => bill != null)
  const needsRefresh =
    last.size > 0 &&
    (!bills.length || bills.some((bill) => bill.state !== "confirmed"))
  return { patches, needsRefresh }
}

export function computeTurnMetadataPatches(params: {
  localAssistantIndices: number[]
  parsedAssistantTurns: MessageTurn[]
  persistedAssistantCount: number
  parsedAssistantTurnsBefore?: number
}): TurnMetadataPatch[] {
  const historyBoundary = Math.min(
    Math.max(
      params.persistedAssistantCount - (params.parsedAssistantTurnsBefore ?? 0),
      0
    ),
    params.parsedAssistantTurns.length
  )
  const sessionTurns = params.parsedAssistantTurns.slice(historyBoundary)
  const offset = sessionTurns.length - params.localAssistantIndices.length
  const patches: TurnMetadataPatch[] = []

  for (let i = 0; i < params.localAssistantIndices.length; i++) {
    const parsedIndex = Math.max(offset, 0) + i
    const parsed = sessionTurns[parsedIndex]
    let usage = parsed?.usage
    let durationMs = parsed?.duration_ms
    let model = parsed?.model
    const completedAt = parsed?.completed_at

    if (i === 0 && offset > 0) {
      for (let j = 0; j < offset; j++) {
        const extra = sessionTurns[j]
        if (extra.usage) usage = mergeUsage(usage, extra.usage)
        if (!model && extra.model) model = extra.model
      }
      durationMs = sumTurnDurations(sessionTurns.slice(0, parsedIndex + 1))
    }

    if (!usage && !durationMs && !model && !completedAt) continue
    patches.push({
      index: params.localAssistantIndices[i],
      usage,
      duration_ms: durationMs,
      model,
      completed_at: completedAt,
    })
  }

  return patches
}
