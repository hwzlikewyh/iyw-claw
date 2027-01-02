import parser from "./widget/normalize.js"
import commentsPage from "./widget/comment-page.js"
import targets from "./widget/targets.js"
import { adviceFailure, hasResults, pageFailure, progress, record, snapshot } from "./run-report.mjs"
import { nextRead } from "./read-queue.mjs"

const DAY_MS = 86_400_000

const INTENT = /预算|询价|多少钱|报价|怎么[卖买]|价格|起订|拿货|怎么联系|联系方式|求推荐|需要|采购|想要|找[厂家]|求购|能[否不]|有货|发我|样品|有链接/u
const asPost = (state, id) => state.posts.find((p) => p.id === id)
const index = (list) => new Map(list.map((p) => [p.id, p]))
const sequence = (query, extra) => ({ query, ...extra })
const safeCount = (value) => Number.isSafeInteger(value) && value >= 0
const eligible = (row) => row.text && needsAdvice(row)

export function newCursor(recipe, width) {
  const list = recipe.targets.map((term) => sequence(targets.queryFor(recipe, term), { requested:term, seen:[] }))
  return { list, threads:[], replies:[], posts:[], advice:[], warnings:[], pending:[], issues:[], width,
    read:0, completed:0, ai:0, aiFailed:0, scanned:0, filtered:0, added:0, comments:0, nested:0, high:0, failed:0, consecutive:0 }
}

function fits(post, recipe) {
  if (recipe.action === "post") return true
  if (post.likes < recipe.minLikes || post.total < recipe.minComments) return false
  if (recipe.exclude.some((term) => post.title.toLowerCase().includes(term.toLowerCase()))) return false
  if (!recipe.days) return true
  const at = Date.parse(post.date)
  return Number.isFinite(at) && at >= Date.now() - recipe.days * DAY_MS
}

function includePost(row, task) {
  const { dedup, preferred } = task.recipe.after
  if (row.pendingMatch === task.id) {
    delete row.pendingMatch
    row.state = "todo"
  }
  if (row.state !== "todo" && dedup) return false
  row.state = "todo"
  if (!preferred || row.tasks.length !== 1) return true
  const advice = row.analysis?.reply
  if (advice && ["hi", "mid"].includes(advice.match)) return true
  row.state = "later"
  row.updated = Date.now()
  if (advice) return false
  row.pendingMatch = task.id
  return true
}

function addPost({ state, task, cursor }, post) {
  if (cursor.posts.includes(post.id)) return
  const { data, added } = parser.mergePage(state, task, { items:[post] })
  Object.assign(state, data)
  const row = asPost(state, post.id)
  cursor.added += added
  if (!includePost(row, task)) return
  cursor.posts.push(post.id)
  if (!task.recipe.comments) return
  const target = row.platform === "mp" ? row.url : row.sourceId
  cursor.threads.push(sequence({ action:"comments", platform:row.platform, target }, { post:row.id, seen:[] }))
}

function applyPosts(ctx, item, page) {
  const { task, cursor } = ctx
  const limit = task.recipe.limit
  const visited = new Set(item.seen)
  for (const post of page.rows) {
    if (visited.size >= limit) break
    if (visited.has(post.id)) continue
    visited.add(post.id)
    cursor.scanned++
    if (fits(post, task.recipe)) addPost(ctx, post)
    else {
      cursor.filtered++
      if (task.recipe.days && !Number.isFinite(Date.parse(post.date))) cursor.missingDate = true
    }
  }
  if (page.next && visited.size < limit && visited.size > item.seen.length) {
    cursor.list.push({ ...item, query:{ ...item.query, next:page.next }, seen:[...visited] })
  }
}

function enqueueReplies(ctx, item, rows) {
  const { task, cursor } = ctx
  if (!task.recipe.sub || item.query.parent) return
  for (const row of rows.filter((v) => !v.parent && v.replies)) {
    const inline = rows.filter((reply) => reply.parent === row.id).length
    if (inline >= row.replies) continue
    const query = { ...item.query, action:"replies", parent:row.id, next:null }
    cursor.replies.push(sequence(query, { post:item.post, seen:[] }))
  }
}

function mergeComments(ctx, post, rows) {
  const { cursor, task } = ctx
  const known = index(post.comments)
  for (const row of rows) {
    const old = known.get(row.id)
    if (!old) {
      if (post.comments.length >= parser.MAX_COMMENTS) { cursor.warnings.push("单帖容量已满"); break }
      post.comments.push(row)
      known.set(row.id, row)
      cursor.comments++
      if (row.parent) cursor.nested++
    }
    // 额度不足时，下一轮仍可处理本次命中的未分析旧评论。
    const target = old || row
    if (task.recipe.after.replies && eligible(target)) cursor.advice.push([post.id, target.id, INTENT.test(target.text)])
  }
}

function applyComments(ctx, item, page) {
  const { task, state, cursor } = ctx
  const post = asPost(state, item.post)
  const parent = item.query.parent
  const rows = commentsPage.selectCommentRows(page.rows, { seen:new Set(item.seen), parent }, {
    limit:task.recipe.comments, sub:task.recipe.sub,
  })
  const ids = rows.filter((row) => parent || !row.parent).map((row) => row.id)
  const seen = [...new Set([...item.seen, ...ids])]
  if (!parent) {
    post.queried = Date.now()
    post.next = page.next
    post.total = Math.max(post.total, page.total, seen.length)
  }
  mergeComments(ctx, post, rows)
  if (post.comments.length >= parser.MAX_COMMENTS) return
  enqueueReplies(ctx, item, rows)
  if (!page.next || seen.length === item.seen.length) return
  if (!parent && seen.length >= task.recipe.comments) return
  const queue = parent ? cursor.replies : cursor.threads
  queue.push({ ...item, query:{ ...item.query, next:page.next }, seen })
}

function acceptPage(ctx, page) {
  const { cursor } = ctx
  const item = cursor.current
  const query = item.query
  if (query.action === "resolve") {
    parser.checkResponse(page.data)
    cursor.list.push(sequence(targets.accountResult(page.data, query), { requested:item.requested, seen:[] }))
    return
  }
  const parsed = parser.parsePage(page.data, query)
  if (item.post) applyComments(ctx, item, parsed)
  else applyPosts(ctx, item, parsed)
}

const needsMatch = (post, task) => post.state === "todo" || post.pendingMatch === task.id
const hasReplyAdvice = (row) => !!row.analysis?.reply
const needsAdvice = (row) => row && !hasReplyAdvice(row) && !row.sent

function acceptAdvice({ state, task, cursor }, advice) {
  const { post, comment } = cursor.current
  const item = asPost(state, post)
  const row = comment ? index(item.comments).get(comment) : item
  if (!row || !advice.sugs.length) throw Error("回复对象变化或建议不完整")
  cursor.ai++
  cursor.consecutive = 0
  if (comment ? !needsAdvice(row) : hasReplyAdvice(row)) return
  row.analysis = { ...row.analysis, reply:advice }
  if (comment && advice.tag === "高意向") cursor.high++
  if (item.pendingMatch === task.id) adjustQueue(item, advice.match)
}

function adjustQueue(item, match) {
  delete item.pendingMatch
  if (item.state !== "later") return
  if (["hi", "mid"].includes(match)) item.state = "todo"
  item.updated = Date.now()
}

function adviceQueue(ctx) {
  const { cursor, task, state } = ctx
  if (cursor.models) return cursor.models
  cursor.consecutive = 0
  const posts = task.recipe.after.match ? cursor.posts.filter((id) => !asPost(state, id)?.analysis?.reply) : []
  const unique = new Map(cursor.advice.map((row) => [row[0] + ":" + row[1], row]))
  const rows = [...unique.values()].sort((a, b) => Number(b[2]) - Number(a[2]))
  cursor.advice = []
  cursor.models = [...posts.map((post) => ({ post })), ...rows.map(([post, comment]) => ({ post, comment }))]
  return cursor.models
}

function analysisInput(state, item, task) {
  const post = asPost(state, item.post)
  if (!post || !needsMatch(post, task)) return
  if (!item.comment && hasReplyAdvice(post)) return
  const row = item.comment && index(post.comments).get(item.comment)
  if (item.comment && !needsAdvice(row)) return
  const { goal, reference } = task.recipe
  return { channel:"reply", post:post.title, comment:row?.text ?? "", goal, reference }
}

function modelStep(ctx) {
  const { cursor, task, state } = ctx
  const { aiCap } = task.recipe
  const queue = adviceQueue(ctx)
  while (queue.length) {
    const item = queue.shift()
    const input = analysisInput(state, item, task)
    if (!input) continue
    if (cursor.ai + cursor.aiFailed >= aiCap) { cursor.warnings.push("已达 AI 分析上限"); return }
    cursor.current = { ...item, ai:true }
    return { kind:"ai", cursor, input }
  }
}

// 仅把单个对象的解析问题隔离。存储、版本、额度与账号错误不能被当作空页跳过。
const LOCAL_FAILURES = ["未找到匹配的抖音号", "未找到唯一同名账号", "无法识别该平台的数据结构",
  "未能识别指定帖子的正文", "返回记录缺少有效标识", "评论与选中的原帖不匹配"]

function receivePage(ctx, result) {
  const { cursor } = ctx
  cursor.read++
  if (result?.issue) return pageFailure(cursor, result.issue, result.halt !== false)
  try {
    acceptPage(ctx, result)
    if (cursor.current.query.action !== "resolve") cursor.completed++
    cursor.consecutive = 0
  } catch (error) {
    if (typeof error.halt === "boolean") return pageFailure(cursor, error.message, error.halt)
    if (!LOCAL_FAILURES.some((prefix) => error.message.startsWith(prefix))) throw error
    pageFailure(cursor, error.message, false)
  }
}

function finishRun({ task, cursor }) {
  const partial = task.running.warnings.length > 0 || cursor.failed > 0 || cursor.aiFailed > 0
  const status = cursor.failed && !hasResults(task.running) ? "failed" : partial ? "partial" : "succeeded"
  if (task.recipe.after.notify && cursor.high) task.alert = { high:cursor.high, at:Date.now() }
  const summary = progress(task, cursor)
  record(task, status, summary)
  return { kind:"done", summary, partial, status }
}

export function advanceRun(ctx, result) {
  const { cursor, task } = ctx
  if (!safeCount(cursor.read) || !safeCount(cursor.ai)) throw Error("采集进度无效")
  if (cursor.current?.ai) {
    if (result?.issue) adviceFailure(cursor, result.issue)
    else acceptAdvice(ctx, result)
  } else if (cursor.current) receivePage(ctx, result)
  delete cursor.current
  const step = nextRead(ctx) || (!cursor.halt && modelStep(ctx))
  snapshot(task, cursor)
  return step || finishRun(ctx)
}
