const MAX_LOG = 30
const MAX_ISSUES = 12
const FAILURE_LIMIT = 3
const names = { search:"关键词搜索", index:"指数查询", resolve:"账号定位", account:"账号作品", post:"原帖", comments:"主评论", replies:"楼中楼", ai:"AI 分析" }

function stage(cursor) {
  const item = cursor.current
  if (!item) return
  const action = item.ai ? "ai" : item.query.action
  const position = item.post ? cursor.posts.indexOf(item.post) + 1 : 0
  const label = (position ? "第 " + position + " 帖 · " : "") + names[action]
  return { action, label, post:item.post, parent:item.query?.parent, more:!!item.query?.next, seen:item.seen?.length }
}

// 只留处理阶段、计数与本地关联键，运行历史不复制评论、分页令牌或外部响应。
export function snapshot(task, cursor) {
  const { read, completed, scanned, filtered, added, comments, nested, ai, aiFailed, failed, issues } = cursor
  const { readCap, sub, comments:limit } = task.recipe
  task.running.stats = { read, completed, scanned, filtered, added, comments, nested, ai, aiFailed, failed, readCap, sub, limit }
  task.running.issues = issues
  task.running.warnings = runWarnings(cursor)
  task.running.stage = stage(cursor)
  task.running.summary = progress(task, cursor)
  task.running.updated = Date.now()
}

export function adviceFailure(cursor, message) {
  cursor.aiFailed++
  cursor.consecutive++
  if (cursor.issues.length < MAX_ISSUES) cursor.issues.push({ ...stage(cursor), message })
  if (cursor.consecutive < FAILURE_LIMIT) return
  cursor.warnings.push("连续多次未得到完整建议，已停止分析")
  cursor.halt = true
}

export function pageFailure(cursor, message, halt) {
  const item = stage(cursor)
  cursor.failed++
  cursor.consecutive++
  if (cursor.issues.length < MAX_ISSUES) cursor.issues.push({ ...item, message })
  if (halt || cursor.consecutive >= FAILURE_LIMIT) cursor.halt = true
  if (cursor.consecutive === FAILURE_LIMIT && !halt) cursor.warnings.push("连续多页未完成，已停止发起新查询")
}

export function hasResults(run) {
  const stats = run.stats
  if (!stats) return /新增 [1-9]\d* 帖|、[1-9]\d* 条评论/u.test(run.summary || "")
  return stats.completed > 0 || stats.scanned > stats.filtered || stats.comments > 0 || stats.ai > 0
}

export function record(task, status, summary) {
  const { mode, model, modelChannel, ticket, started, stats, issues, warnings } = task.running
  const { platform, action } = task.recipe
  const log = { mode, model, modelChannel, ticket, started, at:Date.now(), platform, action, status, summary, stats, issues, warnings }
  task.runs = [log, ...(task.runs || [])].slice(0, MAX_LOG)
  task.updated = log.at
  delete task.running
}

export function interrupt(task, reason, stopped = false) {
  const run = task.running
  const status = stopped ? "cancelled" : hasResults(run) ? "partial" : "failed"
  const prefix = run.stage?.label
  const detail = [prefix, reason].filter(Boolean).join(" · ")
  if (stopped || !run.stage) run.warnings = [...(run.warnings || []), reason]
  if (!stopped && run.stage) {
    run.issues = [...(run.issues || []), { ...run.stage, message:reason }].slice(0, MAX_ISSUES)
    if (run.stats && run.stage.action !== "ai") run.stats.interrupted = true
  }
  const done = run.summary?.startsWith("查询 0 页") ? "" : run.summary
  record(task, status, [done, detail].filter(Boolean).join(" · "))
}

function runWarnings(cursor) {
  const warnings = new Set(cursor.warnings)
  if (cursor.missingDate) warnings.add("无日期的帖子已跳过，可选择不限时间")
  return [...warnings]
}

export function progress(task, cursor) {
  const problems = runWarnings(cursor)
  if (cursor.aiFailed) problems.push(cursor.aiFailed + " 次 AI 分析未完成")
  if (cursor.failed) {
    const first = cursor.issues[0]
    problems.push(cursor.failed + " 页未完成", first.label + " · " + first.message)
  }
  const counts = ["查询 " + cursor.read + " 页"]
  if (cursor.scanned) counts.push("读取 " + cursor.scanned + " 帖")
  if (cursor.filtered) counts.push("筛掉 " + cursor.filtered + " 帖")
  const existing = cursor.scanned - cursor.filtered - cursor.added
  if (existing > 0) counts.push("已有 " + existing + " 帖")
  counts.push("新增 " + cursor.added + " 帖、" + cursor.comments + " 条评论")
  if (cursor.ai) counts.push("分析 " + cursor.ai + " 次")
  if (cursor.high && task.recipe.after.notify) counts.push(cursor.high + " 条高意向")
  return [counts.join("，"), ...problems].join(" · ")
}
