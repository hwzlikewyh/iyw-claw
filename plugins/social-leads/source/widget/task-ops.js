const PLAN_RESERVE = 4096
const planUnknown = (task) => !!task?.plan && (!syncedPlans || !!planError)
const recovering = (task) => task?.recovery?.until > Date.now()
const canEdit = (task) => !task?.running && !recovering(task) && !activePlan(task)?.enabled && !planUnknown(task)
function taskTitle({ title, recipe, input }) {
  const first = recipe.targets[0] || splitTerms(input.targets || "")[0] || "新的采集任务"
  const subject = originalLink(first) ? sourceActions[recipe.action] : first
  return title.trim() || [PLATFORMS[recipe.platform], subject].join(" · ").slice(0, MAX_WORDS)
}
const timePattern = /^(?:[01]\d|2[0-3]):[0-5]\d$/u
const splitTerms = (text) => text.split(/[,，、\n]+/u).map((word) => word.trim()).filter(Boolean)

function saveEditor(editor = ui.editor) {
  const old = currentTask()
  if (!canEdit(old)) throw Error("请先暂停任务并等本次运行结束")
  if (!old && inbox.tasks.length >= MAX_TASKS) throw Error("任务已满，请先整理历史任务")
  const { recipe, title, schedule, input } = structuredClone(editor)
  if (!old || (syncedPlans && !planError)) recipe.concurrency = Math.min(recipe.concurrency || 1, maxConcurrency)
  const task = { ...old, id:old?.id || taskId(), source:"local", updated:Date.now(), title, keyword:taskTitle(editor),
    platform:recipe.platform, action:recipe.action, recipe, schedule, input, next:null }
  delete task.recovery
  const tasks = old ? inbox.tasks.map((item) => item === old ? task : item) : [task, ...inbox.tasks]
  commitPage({ tasks })
  ui.editor = editor
  ui.editing = task.id
  return task
}

function normalizeTarget(value, platform) {
  if (!originalLink(value)) return value
  return publicLink(value, platform).href
}

function collectTerms(key, editor = ui.editor) {
  const { input, recipe } = editor
  const text = document.getElementById(KEY_IDS[key])?.value ?? input[key] ?? ""
  const link = key === "targets" && ["account", "post"].includes(recipe.action)
  const raw = splitTerms(text).map((value) => link ? normalizeTarget(value, recipe.platform) : value)
  const max = link ? URL_LIMIT : MAX_WORDS
  if (raw.some((item) => item.length > max)) throw Error("每项最多 " + max + " 个字符")
  const list = [...new Set([...recipe[key], ...raw])]
  if (list.length > TERM_LIMIT) throw Error("每组最多添加 " + TERM_LIMIT + " 项")
  recipe[key] = list
  input[key] = ""
}

function addTime(editor = ui.editor) {
  const { schedule, input } = editor
  const time = input.time ?? "12:00"
  if (!timePattern.test(time)) throw Error("请填写时间")
  if (schedule.times.includes(time)) throw Error("这个时间已经添加")
  if (schedule.times.length >= MAX_TIMES) throw Error("每天最多设置 12 个时间点")
  schedule.times.push(time)
  schedule.times.sort()
  input.time = ""
}

const missingTimes = (schedule) => !["manual", "interval"].includes(schedule.days) && !schedule.times.length

function validateEditor(editor) {
  const { recipe, schedule } = editor
  if (recipe.action === "index" && recipe.minComments) throw Error("指数不提供评论总数，请把「评论至少」改为 0 再运行")
  if (!recipe.targets.length) throw Error("请先添加关键词、账号或帖子链接")
  if (recipe.targets.length > TERM_LIMIT) throw Error("采集对象过多")
  for (const value of recipe.targets) queryFor(recipe, value)
  if (recipe.goal.length > GOAL_LIMIT || recipe.reference.length > REF_LIMIT) throw Error("请精简业务说明或参考资料")
  if (!zone || missingTimes(schedule)) throw Error("请先设置运行时间和系统时区")
  if (recipe.after.replies && !recipe.comments) throw Error("逐条建议需要先选择评论范围")
}

function planSettings(task, once) {
  const { recipe, schedule } = task
  const plan = activePlan(task)
  const mode = once ? "once" : schedule.mode
  const selected = plan?.enabled && plan.model ? plan : recipe
  const route = hasAI(recipe) && mode !== "remind" ? requestedRoute(selected.model, selected.modelChannel) : {}
  return { task:task.id, title:task.keyword, ...schedule, mode, recipe, timezone:zone,
    id:plan?.id, revision:plan?.revision, ...route }
}

function finalizeEditor() {
  if (!canEdit(currentTask())) return currentTask()
  // 在副本中收齐两组词和时间。任一校验失败时，原输入和已添加项都保留。
  const draft = structuredClone(ui.editor)
  for (const key of ["targets", "exclude"]) collectTerms(key, draft)
  if (draft.input.time && ["daily", "weekdays", "monday"].includes(draft.schedule.days)) addTime(draft)
  const task = saveEditor(draft)
  // 立即呈现已收齐的标签。等待写入时用户可以继续输入，回执不再替换输入框。
  draw()
  return task
}

async function previewPlan(task, once) {
  const recipe = task.recipe
  const when = once ? "手动运行一次" : frequencyText(task.schedule) + " · " + planLabels[task.schedule.mode]
  const model = hasAI(recipe) ? modelCaption(recipe.model || pluginModel(), "", recipe.model ? recipe.modelChannel : pluginChannel()) : "未启用 AI 分析"
  const text = `<p><b>${escape(task.keyword)}</b><br>${escape(when)}<br>${model}</p>${estimate(ui.editor)}
    <p class="meta">本机预览已保留草稿。连接原助理并确认后才能访问数据源、运行模型或启用定时任务。</p>`
  await ask(once ? "运行预览" : "定时设置预览", text, "知道了")
}

function notReady() {
  return ui.reading || ui.loading || currentTask()?.running || recovering(currentTask())
}

async function submitCollection(once) {
  if (notReady()) return
  if (planUnknown(currentTask())) throw Error("请先同步原助理定时任务状态")
  const task = finalizeEditor()
  validateEditor(ui.editor)
  if (!once && task.schedule.days === "manual") return flush()
  if (previewMode) { await flush(); return previewPlan(task, once) }
  checkPlanReady(once)
  await readPage(async () => {
    const active = taskById(task.id)
    if (!active || !sameValue(active.recipe, task.recipe)) throw Error("采集范围已更新，请核对后重试")
    const settings = planSettings(active, once)
    const plan = await tool("iyw_social_schedule", { operation:once ? "run" : "save", settings })
    if (once) {
      if (!plan.ticket) throw Error("未收到任务编号，请同步后查看记录")
      updateState(await tool("read_lead_inbox"))
      return
    }
    await bindPlan(active, plan)
  }, once ? "正在确认采集范围…" : "正在同步定时任务…")
  scheduleRefresh()
  if (once) notify("已提交本次采集，进度见运行记录")
}

function checkPlanReady(once) {
  if (!once && planError) throw Error("请先同步定时任务状态")
  if (new Blob([JSON.stringify(inbox)]).size + PLAN_RESERVE > MAX_FILE) throw Error("请先导出并整理历史任务")
}

async function bindPlan(task, plan) {
  if (!plan.enabled || !plan.revision || plan.task !== task.id) throw Error("请核对原助理的定时任务记录")
  task.plan = plan
  syncedPlans = true
  task.due = false
  plans.set(task.id, plan)
  changed()
  try { await flush() }
  catch { throw Error("原助理已保存计划，插件未能确认绑定，请先暂停并核对记录") }
  notify("已启用 · 下次运行 " + nextStamp(plan.next, plan.timezone))
}

async function saveOnly() {
  if (!canEdit(currentTask())) throw Error("请先暂停任务并等本次运行结束")
  const task = finalizeEditor()
  await flush()
  if (ui.view === "tasks" && task === currentTask()) notify(HOSTED ? "已保存任务，尚未启用" : "已保存在当前页面")
}

async function planAction(task, operation) {
  const row = activePlan(task)
  if (!row) throw Error("计划已变化，请先同步")
  const settings = { task:task.id, id:row.id, revision:row.revision }
  await readPage(async () => {
    const plan = await tool("iyw_social_schedule", { operation, settings })
    if (operation === "remove" && plan.removed === row.id) return plans.delete(task.id)
    if (plan.enabled || plan.id !== row.id) throw Error("请在原助理定时任务中核对状态")
    plans.set(task.id, plan)
  }, "正在更新定时任务…")
}

async function togglePlan(id) {
  const task = taskById(id)
  if (recovering(task)) throw Error("正在补采单页，请等待补采结束")
  if (activePlan(task)?.enabled) {
    await planAction(task, "pause")
    return notify("已暂停定时任务")
  }
  if (id && id !== ui.editing) {
    editCollection(id)
    draw()
  }
  if (ui.editor.schedule.days === "manual") {
    ui.editor.schedule.days = "daily"
    saveEditor()
    draw()
    $("#step-5")?.scrollIntoView({ block:"center" })
    notify("请确认时间和执行方式，再启用定时任务")
    return
  }
  await submitCollection(false)
}

async function stopRun(id) {
  const task = taskById(id)
  if (!task?.running) return
  if (!await ask("停止本次运行", "<p>保留已采集的内容，已发出的请求可能产生费用。定时安排不变。</p>", "停止运行")) return
  await readPage(async () => {
    await tool("scheduled_lead_page", { operation:"stop", task:id, ticket:task.running.ticket, plan:{} })
    updateState(await tool("read_lead_inbox"))
  }, "正在停止…")
}

async function duplicateTask() {
  const editor = structuredClone(ui.editor)
  editor.title = (taskTitle(editor) + " · 副本").slice(0, MAX_WORDS)
  Object.assign(ui, { editing:"", editor })
  saveEditor()
  await flush()
  $(".editor-scroll")?.scrollTo(0, 0)
  notify("已复制为暂停的任务，未复制历史或授权")
}
