import parser from "./widget/normalize.js"
import targets from "./widget/targets.js"

const DAY_MS = 86_400_000
const MAX_LOG = 30
const INTENT = /预算|询价|多少钱|报价|怎么[卖买]|价格|起订|拿货|怎么联系|联系方式|求推荐|需要|采购|想要|找[厂家]|求购|能[否不]|有货|发我|样品|有链接/u
const asPost = (state, id) => state.posts.find((p) => p.id === id)
const index = (list) => new Map(list.map((p) => [p.id, p]))
const sequence = (query, extra) => ({ query, ...extra })
const safeCount = (value) => Number.isSafeInteger(value) && value >= 0
const eligible = (row) => row.text && needsAdvice(row)

export function newCursor(recipe) {
  const list = recipe.targets.map((term) => sequence(targets.queryFor(recipe, term), { requested:term, seen:[] }))
  return { list, threads:[], replies:[], posts:[], advice:[], warnings:[], read:0, ai:0, scanned:0, filtered:0, added:0, comments:0, high:0 }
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
    }
    // 额度不足时，下一轮仍可处理本次命中的未分析旧评论。
    const target = old || row
    if (task.recipe.after.replies && eligible(target)) cursor.advice.push([post.id, target.id, INTENT.test(target.text)])
  }
}

function selectedComments(recipe, item, page) {
  const seen = new Set(item.seen)
  const fresh = page.rows.filter((row) => !seen.has(row.id))
  if (item.query.parent) return fresh.map((row) => ({ ...row, parent:item.query.parent }))
  const roots = fresh.filter((row) => !row.parent).slice(0, recipe.comments - seen.size)
  if (!recipe.sub) return roots
  const ids = new Set(roots.map((row) => row.id))
  return [...roots, ...fresh.filter((row) => ids.has(row.parent))]
}

function applyComments(ctx, item, page) {
  const { task, state, cursor } = ctx
  const post = asPost(state, item.post)
  const parent = item.query.parent
  const rows = selectedComments(task.recipe, item, page)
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
  cursor.read++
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
    if (cursor.ai >= aiCap) { cursor.warnings.push("已达 AI 分析上限"); return }
    cursor.current = { ...item, ai:true }
    return { kind:"ai", cursor, input }
  }
}

export function record(task, status, summary) {
  const { mode, model, ticket, started } = task.running
  const { platform, action } = task.recipe
  const log = { mode, model, ticket, started, at:Date.now(), platform, action, status, summary }
  task.runs = [log, ...(task.runs || [])].slice(0, MAX_LOG)
  task.updated = log.at
  delete task.running
}

export function progress(task, cursor) {
  const warning = [...new Set(cursor.warnings)].join(" · ")
  const dates = cursor.missingDate ? " · 无日期的帖子已跳过，可选择不限时间" : ""
  const high = cursor.high && task.recipe.after.notify ? ` · ${cursor.high} 条高意向` : ""
  const scan = cursor.scanned ? `读取 ${cursor.scanned} 帖，` : ""
  const filter = cursor.filtered ? `筛掉 ${cursor.filtered} 帖，` : ""
  const known = cursor.scanned - cursor.filtered - cursor.added
  const existing = known > 0 ? `已有 ${known} 帖，` : ""
  const spend = cursor.ai ? `，分析 ${cursor.ai} 次` : ""
  const totals = `查询 ${cursor.read} 页，${scan}${filter}${existing}新增 ${cursor.added} 帖、${cursor.comments} 条评论${spend}${high}${dates}`
  return warning ? totals + " · " + warning : totals
}

function nextRead({ state, cursor }) {
  const first = cursor.threads[0]
  if (first && !first.query.next) return cursor.threads.shift()
  while (cursor.replies.length) {
    const item = cursor.replies.shift()
    if (asPost(state, item.post).comments.length < parser.MAX_COMMENTS) return item
  }
  return cursor.threads.shift()
}

function nextStep(ctx) {
  const { task, cursor } = ctx
  const next = cursor.list.shift() || nextRead(ctx)
  if (next && cursor.read < task.recipe.readCap) {
    cursor.current = next
    const input = { ...next.query, requested:next.requested }
    if (input.action === "account" && input.platform === "douyin") input.limit = task.recipe.limit
    return { kind:"read", input, cursor }
  }
  if (next) {
    cursor.warnings.push("已达平台查询上限")
    cursor.list = cursor.threads = cursor.replies = []
  }
  const ai = modelStep(ctx)
  if (ai) return ai
  const summary = progress(task, cursor), partial = cursor.warnings.length > 0
  if (task.recipe.after.notify && cursor.high) task.alert = { high:cursor.high, at:Date.now() }
  record(task, partial ? "partial" : "succeeded", summary)
  return { kind:"done", summary, partial }
}

export function advanceRun(ctx, result) {
  const { cursor, task } = ctx
  if (!safeCount(cursor.read) || !safeCount(cursor.ai)) throw Error("采集进度无效")
  if (cursor.current?.ai) acceptAdvice(ctx, result)
  else if (cursor.current) acceptPage(ctx, result)
  task.running.summary = progress(task, cursor)
  task.running.updated = Date.now()
  return nextStep(ctx)
}
