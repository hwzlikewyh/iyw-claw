const shapes = {
  account: '<circle cx="12" cy="8" r="4"/><path d="M4 21v-2a7 7 0 0 1 7-6h2a7 7 0 0 1 7 6v2Z"/>',
  mp: '<path d="M5 4h15v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4h1Zm3 5h8m-8 4h8m-8 4h4"/>',
  sliders: '<path d="M3 6h6m4 0h8M3 12h12m4 0h2M3 18h3m4 0h11"/><circle cx="11" cy="6" r="2"/><circle cx="17" cy="12" r="2"/><circle cx="8" cy="18" r="2"/>',
  route: '<path d="M5 17v-5a5 5 0 0 1 5-5h6M5 12l8 6h4"/><circle cx="5" cy="19" r="2"/><circle cx="19" cy="7" r="2.5"/><circle cx="19" cy="18" r="2"/>',
  chip: '<rect x="5" y="5" width="14" height="14" rx="3"/><path d="M9 2v3m6-3v3M2 9h3m-3 6h3M9 19v3m6-3v3m4-13h3m-3 6h3M9 9h6v6H9z"/>',
  folder: '<path d="M3 5h7l2 2h9v12H3z"/>',
  play: '<path fill="currentColor" stroke="none" d="M7 3.5v17L21 12z"/>',
  search: '<circle cx="10.5" cy="10.5" r="7"/><path d="m16 16 5 5"/>',
  douyin: '<rect x="3" y="3" width="18" height="18" rx="5"/><path d="m10 8 6 4-6 4Z"/>',
  index: '<path d="M3 18V6m0 12h18M6 14l4-4 4 2 6-7m-4 0h4v4"/>',
  xiaohongshu: '<rect x="5" y="2" width="14" height="20" rx="3"/><path d="M9 7h6m-6 4h6m-6 4h3"/>',
  wechat: '<circle cx="12" cy="12" r="9"/><path d="m10 8 6 4-6 4Z"/>',
  add: '<path d="M12 5v14M5 12h14"/>',
  back: '<path d="m15 6-6 6 6 6"/>', next: '<path d="m9 6 6 6-6 6"/>',
  copy: '<rect x="8" y="8" width="12" height="13" rx="2"/><path d="M15 5V4a1 1 0 0 0-1-1H4a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h1"/>',
  link: '<path d="M14 4h6v6m-9 3 9-9M9 5H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4"/>',
  comment: '<path d="M5 4h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H9l-6 4V6a2 2 0 0 1 2-2Z"/><path d="M7 9h10M7 13h6"/>',
  list: '<path d="M4 5h16M4 12h16M4 19h16"/>',
  grid: '<path d="M4 4h6v6H4zm10 0h6v6h-6zM4 14h6v6H4zm10 0h6v6h-6z"/>',
  focus: '<path d="M4 9V4h5m6 0h5v5m0 6v5h-5M9 20H4v-5"/>',
  check: '<path d="m4 13 5 5L20 6"/>',
  download: '<path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>',
  upload: '<path d="M12 16V4m-5 5 5-5 5 5M4 16v4h16v-4"/>',
  spark: '<path d="m10 4 2.2 6.8L19 13l-6.8 2.2L10 22l-2.2-6.8L1 13l6.8-2.2ZM19 2v6m-3-3h6"/>',
  reload: '<path d="M20 11a8 8 0 1 0-2 7m2-13v6h-6"/>',
  clock: '<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>',
  close: '<path d="m6 6 12 12M18 6 6 18"/>',
}
const icon = (key) => `<svg aria-hidden="true" viewBox="0 0 24 24">${shapes[key]}</svg>`
const escape = (value) => String(value ?? "").replaceAll("&", "&amp;").replaceAll("<", "&lt;")
  .replaceAll(">", "&gt;").replaceAll('"', "&quot;").replaceAll("'", "&#39;")
const busy = () => ui.reading ? "disabled" : ""
const picked = (active) => `aria-pressed="${!!active}"`
const badge = (text) => `<small class="badge">${escape(text)}</small>`
const textDate = (time) => new Date(time).toLocaleString("zh-CN", { hour12: false })
function thumb(post, hero = false) {
  const platform = PLATFORMS[post.platform]
  const image = HOSTED && post.cover ? `<img alt="" referrerpolicy="no-referrer" loading="lazy" src="${escape(post.cover)}">` : ""
  const play = post.platform !== "xiaohongshu" ? `<span class="play">${icon("play")}</span>` : ""
  const cover = `<span class="cover ${post.platform}"><span class="fallback">${icon("comment")}${platform}</span>${image}
    ${hero ? `<span class="platform">${platform}</span>${play}` : ""}</span>`
  return hero && post.url ? `<button data-action="link" aria-label="打开原帖" class="cover-link">${cover}</button>` : cover
}

const shortDate = (value) => field(value, 32).replace(/^\d{4}[-/]/u, "").split(/[-/]/u).map((n) => n.padStart(2, "0")).join("-")
const formatCount = (number) => number < 10_000 ? number : Number((number / 10_000).toFixed(1)) + "万"
const threadCount = (post) => post.comments.filter((row) => !row.parent).length

function progress() {
  const posts = inbox.posts.filter((post) => !ui.task || post.tasks.includes(ui.task))
  const done = posts.filter((post) => !isPending(post)).length
  if (!posts.length || ui.view !== "inbox") return ""
  return `<div class="progress"><span class="meta">已处理 <b>${done}</b> / ${posts.length} 帖</span>
    <progress value="${done}" max="${posts.length}" aria-label="帖子处理进度"></progress></div>`
}

function tools() {
  if (ui.view === "tasks") return `<button data-action="sync" title="同步任务和线索" aria-label="同步任务和线索" ${busy()}>${icon("reload")}</button>
    <button data-action="files" ${busy()}>${icon("upload")} 导入</button>${inbox.tasks.length ? exportControl() : ""}`
  if (!inbox.tasks.length) return ""
  if (ui.view === "review") return exportControl()
  const modes = [["list", "列表"], ["grid", "封面"], ["focus", "专注"]]
  const switcher = modes.map(([mode, title]) =>
    `<button data-layout="${mode}" ${picked(ui.layout === mode)}>${icon(mode)}<span>${title}</span></button>`).join("")
  return `${progress()}<div class="switch">${switcher}</div>`
}

function exportControl() {
  return `<button data-action="export" title="导出本地记录" aria-label="导出本地记录">${icon("download")} 导出</button>`
}

function postRow(post) {
  const hot = post.comments.filter(highIntent).length
  const replies = replyQueue(post).length
  const marked = sentRows(post).length
  const stat = marked ? "已标记 " + marked + " 条" : replies ? replies + " 条可回复" : formatCount(post.total) + " 评论"
  const hit = ui.search && post.comments.find((item) => contains(item, clean(ui.search)))
  const line = hit ? hit.nick + " · " + hit.text : post.title
  return `<button class="post-row" data-post="${escape(post.id)}" ${picked(post.id === ui.post)}>
    ${thumb(post)}<span class="summary">
      <span class="row"><b>${escape(post.author)}</b>${hot ? badge(hot + " 高意向") : ""}</span>
      <span class="clamp">${escape(line)}</span>
      <span class="row meta">${PLATFORMS[post.platform]} <span>${escape(shortDate(post.date))}</span><span class="grow"></span>${stat}</span>
    </span></button>`
}

function filters(posts) {
  const choices = inbox.tasks.map((task) =>
    `<option value="${escape(task.id)}" ${task.id === ui.task ? "selected" : ""}>${escape(task.keyword)} · ${taskCount(task.id)}</option>`).join("")
  const base = pendingPosts()
  const groups = [["all", "全部"], ["match", "高匹配"], ["intent", "高意向"]]
  const tabs = groups.map(([key, name]) => {
    const size = base.filter((post) => matchesFilter(post, key)).length
    return `<button data-filter="${key}" ${picked(ui.filter === key)}>${name} ${size}</button>`
  }).join("")
  const search = `<label class="search">${icon("search")}<input id="query" value="${escape(ui.search)}" placeholder="搜索帖子、作者或评论" aria-label="搜索帖子、作者或评论">
    <button data-action="search" aria-label="清除搜索">${icon("close")}</button></label>`
  return `<div class="filters"><div class="row"><h2>待处理 <small>${posts.length}</small></h2><div class="grow"></div>
    <button data-action="search" class="outline" aria-label="搜索线索" aria-expanded="${ui.searchOpen}">${icon("search")}</button>
    <button data-action="import" class="outline" ${busy()}>${icon("add")} 导入</button></div>
    <select id="task" aria-label="选择任务"><option value="">全部任务 (${inbox.posts.length})</option>${choices}</select>
    ${ui.searchOpen ? search : ""}<div class="row filters-row">${tabs}</div></div>`
}

function emptyState() {
  const headline = !previewMode ? "从一个关键词开始" : "导入线索，开始处理"
  const message = !previewMode ? "选择平台、关键词、账号或指定帖子。支持手动运行和原助理定时采集。" : "粘贴帖子、选择线索备份，或同时导入原版的两个文件。<br><code>dy_videos.json</code> <code>dy_comments.json</code>"
  return `<section class="empty start"><div class="mark">${icon("comment")}</div>
    <h1>${headline}</h1><p>${message}</p>
    <div class="row"><button data-action="new" class="${previewMode ? "outline" : "primary"}">${icon("add")} 新建采集任务</button>
    <button class="${previewMode ? "primary" : "outline"}" data-action="import">${icon("upload")} 导入线索</button></div>
    <span class="meta">筛选意向评论 · 逐条拟回复 · 手动记录跟进</span>
    <details class="evidence"><summary>可导入哪些文件？</summary><p>原版主文件为 dy_videos.json 和 dy_comments.json。可一并选择 annotations.json、oneshot.json、replies.json、hooks.json 和 scripts.json，带入标注、建议和参考资料。也可以单独打开工作台导出的 JSON。</p></details></section>`
}

function queueEmpty() {
  const task = taskById(ui.task) || inbox.tasks.find((item) => item.due) || inbox.tasks[0]
  if (!inbox.posts.length || (ui.task && !taskCount(ui.task))) {
    return `<div class="empty"><h2>${task.due ? "已到提醒时间，等待确认" : "尚未采集到帖子"}</h2>
      <button data-edit-task="${escape(task.id)}">${task.due ? "去确认查询" : "查看采集任务"}</button></div>`
  }
  const pending = inbox.posts.some(isPending)
  return `<div class="empty"><h2>${pending ? "没有匹配的线索" : "待处理已清空"}</h2>
    ${pending ? '<button data-action="reset">清除筛选</button>' : '<button data-view="review">查看复盘</button>'}
    <button data-action="tasks">查看采集任务</button></div>`
}

function inboxView() {
  if (!inbox.tasks.length) return emptyState()
  const posts = listPosts()
  if (!posts.some((post) => post.id === ui.post)) selectPost(posts[0])
  const task = inbox.tasks.find((item) => item.id === ui.task)
  const next = task?.next ? `<button class="more" data-load="${escape(task.id)}" ${busy()}>读取下一页帖子</button>` : ""
  const rows = posts.length ? posts.map(postRow).join("") : queueEmpty()
  const list = `<aside>${filters(posts)}<div id="results">${rows}${next}</div></aside>`
  const detail = posts.length ? detailView(current(), posts) : ""
  return `<section class="workspace ${ui.layout} ${posts.length ? "" : "blank"}">${list}${detail}</section>`
}

function restoreFocus(scroll, anchor, caret) {
  for (const [selector, top] of scroll) {
    const node = $(selector)
    if (node) node.scrollTop = top
  }
  const input = anchor && document.getElementById(anchor)
  if (!input || caret == null) return
  input.focus({ preventScroll: true })
  input.setSelectionRange(caret, caret)
}

function showStatus() {
  if (saveError) return
  $("#status").textContent = ui.reading ? ui.activity : changes === stored ? SAVED : "待保存"
}

function taskHeader() {
  const due = inbox.tasks.filter((task) => task.due).length
  const high = inbox.tasks.reduce((sum, task) => sum + (task.alert?.high || 0), 0)
  $('nav [data-view="tasks"]').textContent = due ? "采集任务 · " + due + " 待确认" : high ? "采集任务 · " + high + " 高意向" : "采集任务"
}

function draw() {
  const focus = document.activeElement
  const anchor = focus?.id
  const caret = focus?.selectionStart
  const scroll = ["#results", "#detail", "#thread", ".job-list", ".editor-scroll", "#body"].map((s) => [s, $(s)?.scrollTop || 0])
  const body = $("#body")
  body.setAttribute("aria-busy", String(ui.reading || ui.loading))
  if (ui.loading) return
  showStatus()
  document.body.dataset.section = ui.view
  document.querySelectorAll("[data-view]").forEach((b) => b.setAttribute("aria-current", b.dataset.view === ui.view ? "page" : "false"))
  $("#tools").innerHTML = modelButton() + tools()
  body.innerHTML = ({ tasks: tasksView, inbox: inboxView, review: reviewView })[ui.view]()
  taskHeader()
  body.inert = ui.reading
  restoreFocus(scroll, anchor, caret)
}
