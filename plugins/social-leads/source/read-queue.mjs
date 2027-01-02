import parser from "./widget/normalize.js"

const MAX_WIDTH = 8

// 主评论优先，楼中楼按独立的父评论分批。同一条分页链只在上一页写入后排下一页。
function nextItems({ state, cursor }, limit) {
  if (cursor.list.length) return [cursor.list.shift()]
  const queue = cursor.threads.length ? cursor.threads : cursor.replies
  const items = []
  while (items.length < limit && queue.length) {
    const item = queue.shift()
    const post = state.posts.find((row) => row.id === item.post)
    if (post && post.comments.length < parser.MAX_COMMENTS) items.push(item)
  }
  if (!items.length && queue === cursor.threads && cursor.replies.length) return nextItems({ state, cursor }, limit)
  return items
}

function inputFor(task, item) {
  const input = { ...item.query, requested:item.requested }
  if (input.action === "account" && input.platform === "douyin") input.limit = task.recipe.limit
  return input
}

export function nextRead(ctx) {
  const { task, cursor } = ctx
  if (cursor.pending.length) {
    cursor.current = cursor.pending.shift()
    return { kind:"pending", cursor }
  }
  if (cursor.halt) return
  const remaining = task.recipe.readCap - cursor.read
  const width = Math.min(cursor.width || 1, MAX_WIDTH, Math.max(1, remaining))
  const items = nextItems(ctx, width)
  if (!items.length) return
  if (remaining <= 0) {
    cursor.warnings.push("已达平台查询上限，未完成" + (items[0].query.action === "replies" ? "楼中楼" : "后续查询"))
    cursor.list = cursor.threads = cursor.replies = []
    return
  }
  cursor.current = items[0]
  // 旧版原助理没有返回批次能力，继续使用单页协议。
  if (!cursor.width) return { kind:"read", input:inputFor(task, items[0]), cursor }
  cursor.pending = items.slice(1)
  return { kind:"batch", input:items.map((item) => inputFor(task, item)), cursor }
}
