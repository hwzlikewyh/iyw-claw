const numericFields = new Set(["days", "limit", "comments", "minLikes", "minComments", "readCap", "aiCap", "concurrency"])
const MAX_FILTER = 99_999_999
const KEY_IDS = { targets:"keyword", exclude:"exclusion" }
const sourceActions = { search:"关键词", account:"跟踪账号", post:"指定帖子", index:"指数选题" }
const byKey = (key) => ui.editor.recipe[key]
const taskFocus = (key) => document.getElementById(KEY_IDS[key])?.focus({ preventScroll:true })

function selectSource(key) {
  const { recipe } = ui.editor
  const original = recipe.platform
  recipe.platform = key === "index" ? "douyin" : key
  if (original !== recipe.platform) defaultFilters(recipe, recipe.action)
  if (key === "index" && recipe.action === "index") return
  if (key === "index") switchTarget("index")
  else if (recipe.action === "index") switchTarget("search")
  else saveEditor()
}

function defaultFilters(recipe, action) {
  if (recipe.filtersEdited !== false) return
  const search = recipe.platform === "douyin" && action === "search"
  Object.assign(recipe, { days:search ? 15 : 0, minLikes:search ? 100 : 0, minComments:search ? 10 : 0 })
}

function switchTarget(action) {
  const { recipe, input } = ui.editor
  if (action === recipe.action) return
  const key = (value) => value === "index" ? "search" : value
  const previous = key(recipe.action)
  input[previous] = { targets:recipe.targets, exclude:recipe.exclude, pending:input.targets, exclusions:input.exclude }
  const cache = input[key(action)] || {}
  defaultFilters(recipe, action)
  if (action === "index" && recipe.filtersEdited !== false) {
    input.savedMinComments = recipe.minComments
    recipe.minComments = 0
  } else if (recipe.action === "index" && input.savedMinComments != null) {
    recipe.minComments = input.savedMinComments
    delete input.savedMinComments
  }
  recipe.action = action
  recipe.targets = cache.targets || []
  recipe.exclude = cache.exclude || []
  input.targets = cache.pending || ""
  input.exclude = cache.exclusions || ""
  saveEditor()
}

function updateAfter(name) {
  const recipe = ui.editor.recipe
  if (name === "sub") recipe.sub = !recipe.sub
  else recipe.after[name] = !recipe.after[name]
  if (name === "match" && !recipe.after.match) recipe.after.preferred = false
  if (name === "replies" && !recipe.after.replies) recipe.after.notify = false
  saveEditor()
}

function discardTag(value) {
  const [key, n] = value.split(":")
  const list = key === "time" ? ui.editor.schedule.times : byKey(key)
  list.splice(Number(n), 1)
  saveEditor()
}

function updateRecipe(key, raw) {
  const { recipe } = ui.editor
  if (["days", "minLikes", "minComments"].includes(key)) recipe.filtersEdited = true
  recipe[key] = numericFields.has(key) ? Math.min(MAX_FILTER, Math.max(0, Math.floor(Number(raw) || 0))) : raw
  if (key === "comments" && !recipe.comments) {
    recipe.sub = false
    recipe.after.replies = recipe.after.notify = false
  }
}

function editField(target) {
  const { field:key, term } = target.dataset
  const editor = ui.editor
  if (term) editor.input[term] = target.value
  else if (target.id === "task-name") editor.title = target.value
  else if (target.id === "new-time") editor.input.time = target.value
  else if (target.id === "interval-hours") editor.schedule.every = Number(target.value)
  else if (target.id === "task-model") Object.assign(editor.recipe, { model:target.value, modelChannel:"" })
  else if (key) updateRecipe(key, target.value)
  else return false
  saveEditor()
  return true
}

function settleTags(key) {
  const draft = structuredClone(ui.editor)
  collectTerms(key, draft)
  saveEditor(draft)
  draw()
  taskFocus(key)
}

function tagKey(event) {
  const term = event.target.dataset.term
  if (!term || event.isComposing || event.keyCode === 229) return
  if (event.key === "Backspace" && !event.target.value) {
    if (!byKey(term).length) return
    byKey(term).pop()
  } else if (!["Enter", ",", "，", "、"].includes(event.key)) return
  event.preventDefault()
  settleTags(term)
}

function taskTyping({ target, isComposing }) {
  if (isComposing || !target.isConnected || !target.closest("#job-form") || target.tagName === "SELECT") return
  try { updateTaskInput(target) } catch (error) { handleError(error) }
}

function updateTaskInput(target) {
  const term = target.dataset.term
  if (term && ui.editor.input[term] === target.value) return
  if (!editField(target)) return
  if (term && /[,，、\n]/u.test(target.value)) return settleTags(term)
  refreshTaskSummary()
}

document.addEventListener("keydown", (event) => {
  if (!event.target.closest("#job-form")) return
  try { tagKey(event) } catch (error) { handleError(error) }
})

// WebView2 选词时最后一次 input 仍可能带 isComposing，结束后不再补发。
document.addEventListener("input", taskTyping)
document.addEventListener("compositionend", taskTyping)

document.addEventListener("change", ({ target }) => {
  if (!target.closest("#job-form") || target.tagName !== "SELECT") return
  try { if (editField(target)) draw() } catch (error) { handleError(error) }
})

function taskEvents() {
  return {
    source:selectSource, kind:switchTarget, rmTag:discardTag, togglePlan, stopRun, recoverPage,
    commitTerm:settleTags, after:updateAfter,
    cadence:(key) => { ui.editor.schedule.days = key; saveEditor() },
    execution:(mode) => { ui.editor.schedule.mode = mode; saveEditor() },
    fillRef:(key) => addReference(key),
  }
}

function taskOperations() {
  return {
    duplicate:duplicateTask, storeTask:saveOnly, enable:() => submitCollection(false),
    pullModels:() => readPage(() => fetchModels(true), "同步模型…"),
    pullSources:() => readPage(syncSources, "核对数据源…"),
    addTime:() => { addTime(); saveEditor() },
    taskList:() => { ui.mobileJobs = !ui.mobileJobs },
  }
}
