
const zone = Intl.DateTimeFormat().resolvedOptions().timeZone
const dayLabels = { manual:"手动", daily:"每天", weekdays:"周一至周五", interval:"按间隔", monday:"每周一" }
const planLabels = { remind:"到点提醒", collect:"自动采集", once:"手动" }
const runLabels = { succeeded:"成功", running:"执行中", failed:"失败", skipped:"已跳过", cancelled:"已停止", partial:"部分完成" }
const plans = new Map()
const sourceCatalog = { status:"idle", sources:[], error:"" }
const liveTasks = () => inbox.tasks.filter((task) => task.source !== "import")
const pad = (num) => String(num).padStart(2, "0")
const activePlan = (task) => plans.get(task?.id)
const currentTask = () => taskById(ui.editing)
const hasAI = (recipe) => recipe.after.match || recipe.after.replies
const MAX_TIMES = 12
const MAX_CONCURRENCY = 8
const DEFAULT_CONCURRENCY = 3
let maxConcurrency = 1
const resultColor = (run) => ({ succeeded:"available", failed:"failure", partial:"partial" }[displayStatus(run)] || "")
const HOURS = 24
const SYNC_MS = 4500
const IDLE_SYNC_MS = 45_000
let syncedPlans = false
let planError = "", synchronizing = false, pollTimer

function initialRecipe() {
  return { platform:"douyin", action:"search", filtersEdited:false, targets:[], exclude:[], days:15, minLikes:100, minComments:10,
    limit:10, comments:0, sub:false, after:{ match:false, preferred:false, replies:false, dedup:true, notify:false },
    model:"", goal:"", reference:"", readCap:30, aiCap:10, concurrency:DEFAULT_CONCURRENCY }
}

function timing(task) {
  if (task?.schedule) return structuredClone(task.schedule)
  const schedule = { days:"manual", times:["09:00"], every:6, mode:"remind" }
  if (!task?.plan?.cron) return schedule
  const [m, h, , , dow] = task.plan.cron.split(" ")
  const days = { "*":"daily", "1-5":"weekdays", 1:"monday" }[dow]
  return { ...schedule, days, times:[pad(h) + ":" + pad(m)], mode:task.plan.mode }
}

function nextStamp(at, timezone = zone) {
  if (!at) return "暂无排期"
  return new Date(at).toLocaleString("zh-CN", { timeZone:timezone, month:"numeric", day:"numeric", hour:"2-digit", minute:"2-digit", hour12:false })
}

function forDay(schedule, date) {
  const day = date.getDay()
  if (schedule.days === "manual") return []
  if (schedule.days === "weekdays" && (day === 0 || day === 6)) return []
  if (schedule.days === "monday" && day !== 1) return []
  if (schedule.days !== "interval") return [...schedule.times].sort()
  return Array.from({ length:Math.ceil(HOURS / schedule.every) }, (_, i) => pad(i * schedule.every) + ":00")
}

function nextSlot(schedule) {
  const now = new Date(), date = new Date()
  const WEEK = 7
  for (let i = 0; i <= WEEK; i++) {
    for (const time of forDay(schedule, date)) {
      const [h, m] = time.split(":").map(Number)
      const at = new Date(date).setHours(h, m, 0, 0)
      if (at > now) return nextStamp(at)
    }
    date.setDate(date.getDate() + 1)
  }
  return "请添加时间"
}

function frequencyText(schedule) {
  if (schedule.days === "interval") return "每 " + schedule.every + " 小时"
  if (schedule.days === "manual") return "手动运行"
  return dayLabels[schedule.days] + " " + (schedule.times.join("、") || "未设置时间")
}

function bindingHint(task, plan) {
  if (planError && task.plan) return "计划待同步"
  if (plan?.enabled && plan.revision !== task.plan?.revision) return "待重新绑定"
  return ""
}

function planLabel(task) {
  if (task.source === "import") return "文件导入"
  const plan = activePlan(task)
  if (recovering(task)) return "正在补采单页"
  if (task.running) return "执行中 · " + task.running.summary
  const binding = bindingHint(task, plan)
  if (binding) return binding
  const schedule = timing(task)
  if (plan?.enabled) return frequencyText(schedule) + " · 下次 " + nextStamp(plan.next, plan.timezone)
  return schedule.days === "manual" ? "手动运行" : "已暂停 · " + frequencyText(schedule)
}

function newCollection() {
  loadTaskOptions()
  Object.assign(ui, { editing:"", view:"tasks", editor:{ title:"", recipe:initialRecipe(), schedule:timing(), input:{} } })
}

function editCollection(id) {
  const task = taskById(id)
  if (!task) return newCollection()
  const legacy = { ...initialRecipe(), platform:task.platform, action:task.action || "search", targets:[task.keyword], days:0, minLikes:0, minComments:0 }
  const editor = { title:task.title ?? task.keyword, recipe:structuredClone(task.recipe || legacy),
    schedule:timing(task), input:structuredClone(task.input || {}) }
  // 旧任务没有标记，沿用用户已保存的筛选值。指数只在重新编辑保存后应用新约束。
  editor.recipe.filtersEdited ??= !!task.recipe
  if (editor.recipe.action === "index" && editor.recipe.minComments) {
    editor.input.savedMinComments = editor.recipe.minComments
    editor.recipe.minComments = 0
  }
  Object.assign(ui, { editing:id, editor, view:"tasks" })
}

async function syncPlans() {
  if (previewMode) { plans.clear(); maxConcurrency = MAX_CONCURRENCY; return }
  try {
    const result = await tool("iyw_social_schedule", { operation:"list" })
    plans.clear()
    for (const plan of result.plans) plans.set(plan.task, plan)
    maxConcurrency = Number.isInteger(result.maxConcurrency) ? Math.max(1, Math.min(result.maxConcurrency, MAX_CONCURRENCY)) : 1
    syncedPlans = true
    planError = ""
  } catch (error) {
    plans.clear()
    planError = error.message || "暂时无法读取定时计划"
  }
}

async function syncSources() {
  if (previewMode || sourceCatalog.status === "loading") return
  sourceCatalog.status = "loading"
  try {
    const result = await tool("iyw_social_sources")
    Object.assign(sourceCatalog, { status:"ready", sources:result.sources, error:"" })
  } catch (error) {
    Object.assign(sourceCatalog, { status:"error", sources:[], error:error.message })
  }
}

async function showTasks() {
  if (!ui.editor || (ui.editing && !currentTask())) {
    const latest = liveTasks().sort((a, b) => b.updated - a.updated)[0]
    editCollection(latest?.id)
  }
  ui.view = "tasks"
  if (previewMode) return
  await refreshInbox()
  loadTaskOptions()
}

function loadTaskOptions() {
  if (previewMode) return
  if (sourceCatalog.status === "idle") void syncSources().then(refreshSourcePanel)
  if (modelInfo.status === "idle") void fetchModels().then(refreshModelField)
}

async function openCollection(id) {
  const entering = ui.view !== "tasks"
  editCollection(id)
  if (entering) await showTasks()
}

function scheduleRefresh() {
  clearTimeout(pollTimer)
  if (previewMode || document.hidden) return
  if (ui.view === "tasks" && ui.recoveryDeadline <= Date.now() && !busySync()) draw()
  const tasks = liveTasks()
  const running = tasks.some((task) => task.running || recovering(task))
  const waiting = ui.view === "tasks" && Number.isFinite(ui.recoveryDeadline)
  if (!running && !waiting && !tasks.some((task) => task.plan || activePlan(task)?.enabled)) return
  pollTimer = setTimeout(refreshOnFocus, running || waiting ? SYNC_MS : IDLE_SYNC_MS)
}

function updateState(next) {
  if (next.revision <= inbox.revision) return
  const previous = new Map(inbox.tasks.map((task) => [task.id, task]))
  inbox = rememberInbox(next)
  for (const task of liveTasks()) {
    const old = previous.get(task.id)
    if (old?.running && !task.running && task.runs?.length) notify(task.runs[0].summary)
  }
  restoreTaskEditor()
}

function restoreTaskEditor() {
  if (ui.task && !taskById(ui.task)) ui.task = ""
  if (ui.editing && ui.editor) {
    const visible = ui.view
    editCollection(ui.editing)
    ui.view = visible
  }
}

async function refreshInbox() {
  if (saveError || ui.loading || ui.reading) return
  await readPage(async () => {
    updateState(await tool("read_lead_inbox"))
    await syncPlans()
  }, "同步中…")
  scheduleRefresh()
}

const busySync = () => ui.reading || ui.loading || writing || saveError || changes !== stored || $("#sheet").open
async function readUpdates() {
  const mark = changes
  const next = await tool("read_lead_inbox")
  if (changes !== mark || busySync()) return
  const newer = next.revision > inbox.revision
  if (newer) updateState(next)
  const before = JSON.stringify([...plans, planError, maxConcurrency])
  if (ui.view === "tasks" && !liveTasks().some((row) => row.running)) await syncPlans()
  if (newer || before !== JSON.stringify([...plans, planError, maxConcurrency])) draw()
}

async function refreshOnFocus() {
  if (previewMode || synchronizing || document.hidden) return
  try {
    synchronizing = true
    if (!busySync()) await readUpdates()
  } catch { notify("未能同步任务，可在采集页手动刷新") }
  finally { synchronizing = false; scheduleRefresh() }
}
window.addEventListener("focus", refreshOnFocus)
document.addEventListener("visibilitychange", refreshOnFocus)
