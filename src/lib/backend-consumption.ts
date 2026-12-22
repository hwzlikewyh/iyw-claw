import type { DbConversationDetail, TurnUsage } from "./types"

const EMPTY_USAGE: TurnUsage = {
  input_tokens: 0,
  output_tokens: 0,
  cache_read_input_tokens: 0,
  cache_creation_input_tokens: 0,
}

export function applyBackendConsumption(
  detail: DbConversationDetail
): DbConversationDetail {
  const points = detail.backend_consumption
  const ledgerOnly =
    detail.summary.agent_type === "codex" ||
    detail.summary.agent_type === "claude_code"
  if (ledgerOnly) detail = clearUnverifiedTurnPoints(detail)
  if (!points) {
    return {
      ...detail,
      session_stats: {
        ...(detail.session_stats ?? {
          total_usage: null,
          total_duration_ms: 0,
        }),
        // 本次权威读取无法核对时，不能沿用上一次登录身份的金额。
        confirmed_consumption: { amount: null, state: "unavailable" },
      },
    }
  }
  // 追加输入可能把同一原生回复拆成几段，补读或翻页时只给末段挂账。
  const last = new Map<string, number>()
  detail.turns.forEach((turn, index) => {
    if (turn.role === "assistant")
      last.set(turn.fork_message_id ?? turn.id, index)
  })
  return {
    ...detail,
    turns: detail.turns.map((turn, index) => {
      const id = turn.fork_message_id ?? turn.id
      if (last.get(id) !== index) return turn
      const confirmed = points.turns[id]
      return confirmed
        ? {
            ...turn,
            usage: {
              ...(turn.usage ?? confirmed.usage ?? EMPTY_USAGE),
              confirmed_points: confirmed,
            },
          }
        : turn
    }),
    session_stats: {
      ...(detail.session_stats ?? { total_usage: null, total_duration_ms: 0 }),
      confirmed_consumption: points.session,
      total_usage: detail.session_stats?.total_usage
        ? {
            ...detail.session_stats.total_usage,
            confirmed_points: points.session,
          }
        : null,
    },
  }
}

function clearUnverifiedTurnPoints(
  detail: DbConversationDetail
): DbConversationDetail {
  const clear = (usage: TurnUsage): TurnUsage => ({
    ...usage,
    // 同一原生回合的账单只挂在末条消息，中间消息没有独立账单。
    confirmed_points: detail.backend_consumption
      ? null
      : { amount: null, state: "unavailable" },
  })
  return {
    ...detail,
    turns: detail.turns.map((turn) =>
      turn.usage ? { ...turn, usage: clear(turn.usage) } : turn
    ),
    session_stats: detail.session_stats
      ? {
          ...detail.session_stats,
          total_usage: detail.session_stats.total_usage
            ? clear(detail.session_stats.total_usage)
            : null,
        }
      : detail.session_stats,
  }
}
