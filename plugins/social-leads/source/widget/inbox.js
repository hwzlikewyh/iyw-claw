let inbox = { revision: 0, tasks: [], posts: [] }
const ui = {
  view: "inbox", layout: "list", filter: "all", task: "", search: "", commentSearch: "",
  post: "", target: "", channel: "reply", loading: true, reading: false, searchOpen: false, showComments: false, showOriginal: false,
}
const SAVE_DELAY = 650
const MARKS = { todo: "待处理", later: "稍后跟进", skip: "不合适", done: "已完成", sent: "已标记发出" }
const SIGNAL = /(预算|询价|多少钱|报价|怎么[卖买]|价格|起订|拿货|怎么联系|联系方式|求推荐|需要|采购|想要|找[厂家]|求购|能[否不]|有货|发我|样品|有链接)/u
const intent = (entry) => entry.text.match(SIGNAL)?.[0] || ""
const current = () => inbox.posts.find((item) => item.id === ui.post)
const recipient = () => current()?.comments.find((item) => item.id === ui.target) ?? current()
const draftOwner = () => ui.channel === "dm" ? current() : recipient()
const receiptKey = () => ui.channel === "dm" ? "dmSent" : "sent"
const isPending = (item) => item.state === "todo"
const taskCount = (id) => inbox.posts.filter((item) => item.tasks.includes(id)).length
const clean = (text) => text.trim().toLocaleLowerCase()
const contains = (item, query) => [item.text, item.nick].some((s) => clean(s).includes(query))
let changes = 0, stored = 0, writing, timer, saveError = ""

async function reload() {
  if (writing || ui.reading) return
  clearTimeout(timer)
  ui.loading = true
  try {
    inbox = rememberInbox(await tool("read_lead_inbox"))
    changes = stored = 0
    ui.loading = false
    saveError = ""
    $("#issue").hidden = true
    if (ui.view === "tasks") {
      await syncPlans()
      editCollection(ui.editing)
    }
    draw()
    scheduleRefresh()
    restoreModelLabel()
  } catch (error) {
    showError(error.message)
    throw error
  }
}

function showError(reason) {
  saveError = reason
  $("#status").textContent = ui.loading ? "加载失败" : "尚未保存"
  const issue = $("#issue")
  issue.hidden = false
  issue.replaceChildren(document.createTextNode(reason))
  for (const [id, name] of [["retry", "重试"], ["export", "导出"], ["reload", "重新载入"]]) {
    if (ui.loading && id !== "retry") continue
    const button = document.createElement("button")
    button.dataset.action = id
    button.textContent = name
    issue.append(button)
  }
}

function changed() {
  changes++
  clearTimeout(timer)
  $("#status").textContent = "待保存"
  if (!saveError) timer = setTimeout(() => flush().catch(() => {}), SAVE_DELAY)
}

async function writePending() {
  const MAX_CONFLICTS = 3
  let conflicts = 0
  while (stored !== changes) {
    const marker = changes
    $("#status").textContent = "保存中…"
    const snapshot = structuredClone(inbox)
    const result = await writeSnapshot(snapshot)
    if (!result) {
      if (++conflicts >= MAX_CONFLICTS) throw Error("后台正在写入，请稍后重试保存")
      continue
    }
    const { revision } = result
    if (revision !== inbox.revision + 1) throw Error("保存版本不匹配，请导出后重新载入")
    inbox.revision = revision
    savedSnapshot = { ...snapshot, revision }
    stored = marker
    saveError = ""
    $("#issue").hidden = true
    $("#status").textContent = SAVED
  }
}

async function flush() {
  clearTimeout(timer)
  if (writing) return writing
  if (changes === stored) return
  writing = writePending().catch((error) => {
    showError(error.message)
    throw error
  }).finally(() => { writing = undefined })
  return writing
}

function matchesFilter(post, filter) {
  if (filter === "match") return matchLevel(post) === "hi"
  if (filter === "intent") return post.comments.some(highIntent)
  return true
}

function pendingPosts() {
  const query = clean(ui.search)
  return inbox.posts.filter(isPending).filter((post) => !ui.task || post.tasks.includes(ui.task))
    .filter((post) => !query || clean(post.title + " " + post.author).includes(query) || post.comments.some((item) => contains(item, query)))
}

function listPosts() {
  const posts = pendingPosts().filter((post) => matchesFilter(post, ui.filter))
  const scores = new Map(posts.map((post) => [post, post.comments.filter((item) => item.guide?.sugs.length || aiGuide(item)?.sugs.length).length]))
  return posts.sort((a, b) => Number(matchLevel(b) === "hi") - Number(matchLevel(a) === "hi") || scores.get(b) - scores.get(a))
}

function replyQueue(post) {
  const guided = post.comments.filter((row) => row.text && (row.guide?.sugs.length || row.guide?.note || aiGuide(row)?.sugs.length))
  const rows = guided.length ? guided : post.comments.filter((row) => row.text)
  return [...rows].sort((a, b) => priority(b) - priority(a))
}

function priority(row) {
  if (highIntent(row)) return 2
  return !row.guide && intent(row) ? 1 : 0
}

function commentsFor(post) {
  const query = clean(ui.commentSearch)
  const matches = post.comments.filter((item) => !query || contains(item, query))
  return matches.filter((item) => threadFilter(item, ui.commentFilter))
}

function selectPost(post, target) {
  ui.post = post?.id || ""
  ui.commentSearch = ""
  ui.commentFilter = "all"
  ui.showComments = ui.showOriginal = false
  const rows = post ? replyQueue(post) : []
  ui.target = target ?? recentTargets.get(ui.post) ?? (rows.find(isPending) ?? rows[0])?.id ?? ""
  ui.channel = "reply"
}

function addComments(post, items) {
  const known = new Set(post.comments.map((row) => row.id))
  const fresh = []
  for (const row of items) {
    if (known.has(row.id)) continue
    known.add(row.id)
    fresh.push(row)
  }
  if (fresh.length + post.comments.length > MAX_COMMENTS) throw Error("单帖最多保留 1200 条评论")
  post.comments.push(...fresh)
  return fresh.length
}

function addPosts(task, items, paginating) {
  const { data, added } = mergePage(inbox, task, { items, paginating })
  commitPage(data)
  return added
}

function commitPage(data) {
  const merged = { ...inbox, ...data }
  if (new Blob([JSON.stringify(merged)]).size > MAX_FILE) throw Error("此页超出 6 MB 容量，未更改原有线索。请先导出并整理任务。")
  inbox = merged
  changed()
}

function openTask(task) {
  if (task.alert) { delete task.alert; changed() }
  Object.assign(ui, { task: task.id, search: "", searchOpen: false, filter: "all", view: "inbox", layout: "list" })
  selectPost(listPosts()[0])
}

async function collect(task, next) {
  const query = { action: task.action || "search", platform: task.platform, target: task.keyword, next }
  const result = await tool("iyw_social_read", query)
  const { rows, next: cursor } = parsePage(result.data, query)
  const record = { ...task, due: false, next: cursor, updated: Date.now(), source: result.source }
  const added = addPosts(record, rows, !!next)
  openTask(record)
  notify(rows.length ? `读取 ${rows.length} 条帖子，新增 ${added} 条` : "本页没有匹配的帖子，试试其他关键词")
}

async function collectComments(post, next) {
  const query = { action: "comments", platform: post.platform, target: post.platform === "mp" ? post.url : post.sourceId, next }
  const result = await tool("iyw_social_read", query)
  const page = parsePage(result.data, query)
  const updated = { ...post, comments: [...post.comments], next: page.next, queried: Date.now() }
  const added = addComments(updated, page.rows)
  if (next && !added) updated.next = null
  updated.total = Math.max(page.total, post.total, updated.comments.length)
  commitPage({ posts: inbox.posts.map((item) => item === post ? updated : item) })
  if (post.id === ui.post && added && !ui.target) selectPost(updated)
  notify(page.rows.length ? `读取 ${page.rows.length} 条评论，新增 ${added} 条` : "本页没有可用评论")
}

async function readPage(operation, activity = "查询中…") {
  if (ui.reading || ui.loading) return
  if (saveError) throw Error("请先解决保存问题再查询")
  ui.activity = activity
  ui.reading = true
  draw()
  try {
    await flush()
    await operation()
    await flush()
  } finally {
    ui.reading = false
    draw()
  }
}

function setState(item, state) {
  delete item.pendingMatch
  item.state = state
  item.updated = Date.now()
  changed()
}

function markSent() {
  const row = draftOwner()
  const text = draftText()
  const original = availableAdvice().some((option) => suggestionText(row, option) === text)
  row[receiptKey()] = { at: Date.now(), channel: ui.channel, text, original }
  if (row !== current()) setState(row, "sent")
  else changed()
  notify("已记录手动发送，未向平台发送消息")
}

function eraseTask(id) {
  inbox.tasks = inbox.tasks.filter((task) => task.id !== id)
  for (const post of inbox.posts) post.tasks = post.tasks.filter((key) => key !== id)
  inbox.posts = inbox.posts.filter((post) => post.tasks.length)
  if (ui.task === id) ui.task = ""
  if (ui.editing === id) newCollection()
  changed()
}
