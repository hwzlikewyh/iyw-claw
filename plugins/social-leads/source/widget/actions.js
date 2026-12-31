const resetFilter = () => Object.assign(ui, { filter: "all", search: "", searchOpen: false, task: "", view: "inbox" })
const taskById = (id) => inbox.tasks.find((item) => item.id === id)
const postById = (id) => inbox.posts.find((item) => item.id === id)
const handleError = (error) => notify(error.message || "操作未完成")
const copyDraft = async () => {
  const draft = $("#draft")
  try {
    await navigator.clipboard.writeText(draft.value)
    notify("已复制，尚未发送")
  } catch {
    draft.focus()
    draft.select()
    notify("已选中文本，请使用系统复制快捷键")
  }
}

function advance(state) {
  const rows = listPosts()
  const post = current()
  const index = rows.indexOf(post)
  setState(post, state)
  const next = rows.slice(index + 1).find(isPending) ?? rows.slice(0, index).find(isPending)
  selectPost(next || listPosts()[0])
  if (!next && !listPosts().length) notify("当前队列已处理完，可在复盘中查看记录")
}

function movePost(value) {
  const posts = listPosts()
  const post = posts[(posts.indexOf(current()) + Number(value) + posts.length) % posts.length]
  if (post) selectPost(post)
}

function moveComment(value) {
  const queue = replyQueue(current())
  const rows = queue.includes(recipient()) ? queue : current().comments.filter((item) => item.text)
  const comment = rows[rows.indexOf(recipient()) + Number(value)]
  if (comment) selectRecipient(comment.id)
}

async function confirmErase(id) {
  const task = taskById(id)
  if (!canEdit(task)) throw Error("请先暂停定时任务，等运行结束后同步")
  const removed = inbox.posts.filter((post) => post.tasks.length === 1 && post.tasks.includes(id))
  const text = `<p>移除“${escape(task.keyword)}”将同时移除只属于此任务的 ${removed.length} 条帖子及其草稿。与其他任务共享的记录会保留。建议先导出备份。</p>`
  if (!await ask("移除任务", text, "确认移除")) return
  if (activePlan(task)) await planAction(task, "remove")
  eraseTask(id)
  await flush()
}

async function confirmReload() {
  if (changes === stored || await ask("重新载入", "<p>将放弃本窗口未保存的改动。建议先导出记录。</p>", "放弃并载入")) await reload()
}

function selectRecipient(target) {
  ui.target = target
  if (ui.post) recentTargets.set(ui.post, target)
  ui.channel = "reply"
}

const commands = {
  ...taskOperations(),
  models: modelSettings, new: newCollection, tasks: showTasks, sync: refreshInbox,
  queryNow: () => submitCollection(true),
  import: importLead, files: () => $("#upload").click(), export: exportInbox,
  reset: resetFilter, analyze: analyzeLead, assist: askAssistant, copy: copyDraft,
  retry: () => ui.loading ? reload() : flush(), reload: confirmReload,
  author: () => selectRecipient(""), done: () => advance("done"),
  skip: () => movePost(1), later: () => advance("later"), reject: () => advance("skip"),
  search: () => { ui.searchOpen = !ui.searchOpen; ui.search = "" }, restore: restoreDraft,
  link: () => request("ui/open-link", { url: current().url }),
  comments: () => readPage(() => collectComments(current(), null)),
  moreComments: () => readPage(() => collectComments(current(), current().next)),
  sent: confirmSent, resetSuggestion,
  undoSent: () => undoReceipt(draftOwner(), receiptKey()),
}

const events = {
  ...taskEvents(),
  action: (key) => commands[key]?.(),
  layout: (mode) => { ui.layout = mode },
  view: (view) => view === "tasks" ? showTasks() : (ui.view = view),
  editTask: openCollection,
  filter: (filter) => { ui.filter = filter },
  task: (id) => openTask(taskById(id)),
  channel: (channel) => { ui.channel = channel },
  target: selectRecipient, reply:chooseThread,
  commentFilter: (value) => { ui.commentFilter = value },
  suggestion: chooseSuggestion,
  candidate: (index) => applySuggestion(aiGuide(draftOwner(), ui.channel)?.sugs[index]),
  commentStep: moveComment, postStep: movePost,
  review: restoreEntry,
  original: async (index) => {
    selectRecipient("")
    await chooseSuggestion(index)
  },
  post: (id) => {
    const post = postById(id)
    const match = ui.search && post.comments.find((item) => item.text && contains(item, clean(ui.search)))
    selectPost(post, match?.id)
    if (ui.layout === "grid" || matchMedia("(max-width: 720px)").matches) ui.layout = "focus"
  },
  load: (id) => readPage(() => collect(taskById(id), taskById(id).next)),
  erase: confirmErase,
}

function resetScroll(previous) {
  if (previous[0] !== ui.post || previous[1] !== ui.target) $("#detail")?.scrollTo(0, 0)
  if (previous[2] !== ui.view) $("#body").scrollTo(0, 0)
}

async function click(button) {
  const data = button.dataset
  if (data.action === "cancel") { $("#sheet").close(); return }
  if (ui.loading && data.action !== "retry") return
  const name = Object.keys(data).find((key) => Object.hasOwn(events, key))
  if (!name || ui.reading) return
  const previous = [ui.post, ui.target, ui.view]
  if (selectingJob(data)) ui.mobileJobs = false
  await events[name](data[name], data)
  if (handledInside(data)) return
  draw()
  resetScroll(previous)
  focusAction(data)
}

const selectingJob = (data) => data.editTask || data.action === "new"
const handledInside = (data) => data.fillRef || data.commitTerm || ["copy", "export", "assist", "link", "import", "storeTask"].includes(data.action)

function focusAction(data) {
  const target = { new: "#task-name", search: "#query", author: "#draft" }[data.action]
  if (target) $(target)?.focus()
  if (selectingJob(data)) $(".editor-scroll")?.scrollTo(0, 0)
  if (data.original != null || data.candidate != null || data.reply != null) $("#draft")?.focus()
}

document.addEventListener("click", (event) => {
  const button = event.target.closest("button")
  if (button && !button.disabled) void click(button).catch(handleError)
})

document.addEventListener("compositionend", ({ target }) => {
  if (target.id === "query" || target.id === "comment-query") applySearch(target)
})

function editDraft(target) {
  draftOwner().drafts[ui.channel] = target.value
  const row = draftOwner()
  $("#length").textContent = letterCount(row, target.value)
  $("#draft-hint").innerHTML = draftHint(row, target.value)
  $("#reset-suggestion").hidden = !baseline(row) || !hasChanges(row, target.value)
  for (const key of ["sent", "copy"]) {
    const button = $(`[data-action="${key}"]`)
    if (button) button.disabled = !target.value.trim()
  }
  refreshSelection()
  changed()
}

document.addEventListener("input", ({ target, isComposing }) => {
  if (target.id === "draft") editDraft(target)
  if (!isComposing) applySearch(target)
})

function applySearch(target) {
  if (target.id === "query") { ui.search = target.value; draw() }
  if (target.id === "comment-query") {
    ui.commentSearch = target.value
    draw()
  }
}

document.addEventListener("toggle", ({ target }) => {
  if (!target.isConnected) return
  if (target.id === "comments") ui.showComments = target.open
  if (target.id === "original") ui.showOriginal = target.open
}, true)

document.addEventListener("keydown", ({ target, key, isComposing }) => {
  if (key === "Escape" && target.id === "query" && !isComposing) {
    commands.search()
    draw()
    $('[data-action="search"]').focus()
  }
})

document.addEventListener("change", ({ target }) => {
  if (target.id === "recipient") { selectRecipient(target.value); draw(); $("#detail").scrollTo(0, 0) }
  if (target.id === "task") { ui.task = target.value; draw() }
  if (target.id === "upload") {
    const files = Array.from(target.files)
    target.value = ""
    void importFiles(files).catch(handleError)
  }
})

document.addEventListener("error", ({ target }) => {
  if (target instanceof HTMLImageElement) target.remove()
}, true)
window.addEventListener("pagehide", () => { void flush().catch(() => {}) })
connect().catch((error) => showError(error.message))
