const toggleBlocked = (task, enabled) => (task?.running && !enabled) || recovering(task) || planUnknown(task)
function taskToggle(task) {
  const enabled = !!activePlan(task)?.enabled
  const title = enabled ? "暂停定时任务" : "启用定时任务"
  if (task?.source === "import") return ""
  const disabled = toggleBlocked(task, enabled)
  return `<button role="switch" class="task-toggle" data-toggle-plan="${escape(task?.id)}" aria-checked="${enabled}" title="${title}" aria-label="${title}" ${disabled ? "disabled" : ""}><i class="toggle"></i></button>`
}

function taskRow(task) {
  const source = task.source === "import" ? "导入" : sourceNames[taskSource(task)]
  const run = task.runs?.[0]
  const last = run ? nextStamp(run.at) + " · " + (runLabels[displayStatus(run)] || "") + " · " + run.summary : "还没跑过"
  const info = task.source === "import" ? taskCount(task.id) + " 帖 · " + nextStamp(task.updated) : last
  return `<div class="task-item ${ui.editing === task.id ? "chosen" : ""}">
    <button class="task-row" data-edit-task="${escape(task.id)}" ${picked(ui.editing === task.id)}>
    <span class="row"><small>${source}</small><b class="grow">${escape(task.keyword)}</b></span>
    <span class="meta">${escape(planLabel(task))}</span>
    <span class="meta ${resultColor(run)}" title="${escape(info)}">${escape(info)}</span>
    ${task.due ? badge("待确认") : ""}</button>${taskToggle(task)}</div>`
}

function agenda() {
  const now = new Date(), time = pad(now.getHours()) + ":" + pad(now.getMinutes())
  const rows = liveTasks().filter((task) => activePlan(task)?.enabled && activePlan(task).revision === task.plan?.revision)
    .flatMap((task) => forDay(timing(task), now).map((slot) => ({ slot, task }))).sort((a, b) => a.slot.localeCompare(b.slot))
  const next = rows.findIndex((row) => row.slot > time)
  const items = rows.map(({ task, slot }, i) => `<button data-edit-task="${escape(task.id)}" class="agenda-row ${slot <= time ? "past" : ""}">
    <b>${slot}</b><span class="grow">${escape(task.keyword)}</span>${i === next ? badge("下一次") : ""}</button>`)
  const hint = previewMode ? "预览未连接原助理定时服务。" : "今天没有定时运行。启用后会排在这里。"
  return `<div class="agenda"><h3>今日计划</h3>${items.join("") || `<p class="meta">${escape(planError || hint)}</p>`}</div>`
}

function sourceStatus(key, known) {
  if (previewMode) return ["未连接", ""]
  const last = liveTasks().flatMap((task) => task.runs || []).filter((run) =>
    run.mode !== "remind" && run.platform && taskSource(run) === key && sourceActions[run.action]
  ).sort((a, b) => b.at - a.at)[0]
  if (!last) return [known ? "已发现工具" : "待核验", ""]
  const label = sourceActions[last.action] + " · " + (runLabels[displayStatus(last)] || "待核对")
  const color = resultColor(last)
  return [label, color, nextStamp(last.at) + " · " + last.summary]
}

function sourcePanel() {
  const rows = Object.entries(sourceNames).map(([key, label]) => {
    const known = sourceCatalog.sources.includes(key)
    const [status, color, detail] = sourceStatus(key, known)
    return `<div class="row meta"><span class="source-logo ${key}">${icon(key)}</span><span class="grow">${label}</span>
      <span class="availability ${color}" title="${escape(detail || status)}">${escape(status)}</span></div>`
  }).join("")
  const hint = sourceCatalog.status === "loading" ? "正在核对账号目录…" : sourceCatalog.error
  return `<div class="row"><h3 class="grow">数据源</h3><button aria-label="核对数据源" data-action="pullSources" ${previewMode ? "disabled" : ""}>${icon("reload")}</button></div>
    ${rows}<p class="meta">${escape(hint || "显示最近一次采集结果。刷新只核对工具目录，不发起查询。")}</p>`
}

function refreshSourcePanel() {
  if ($("#source-panel")) $("#source-panel").innerHTML = sourcePanel()
}

function taskList() {
  const enabled = [...plans.values()].filter((plan) => plan.enabled).length
  const list = inbox.tasks.map(taskRow).join("") || '<p class="meta no-jobs">暂时没有任务。创建后会自动保留草稿。</p>'
  return `<aside class="collection-list"><div class="row list-top"><h2>采集任务</h2><span class="meta grow">${enabled} 个启用</span>
    <button data-action="new" class="outline">${icon("add")} 新建任务</button></div>
    <div class="job-list"><div id="job-rows">${list}</div>${agenda()}<div id="source-panel">${sourcePanel()}</div></div></aside>`
}

function usage(editor) {
  const { recipe, schedule, input } = editor
  const units = new Set([...recipe.targets, ...splitTerms(input.targets || "")]).size
  const posts = units * (recipe.action === "post" ? 1 : recipe.limit)
  const DOUYIN_SEARCH_PAGE = 8, STANDARD_PAGE = 10, PER_PAGE = 20, FULL_SAMPLE = 200
  const PER_SEARCH = recipe.platform === "douyin" && recipe.action === "search" ? DOUYIN_SEARCH_PAGE : STANDARD_PAGE
  const sampled = recipe.comments === MAX_COMMENTS ? FULL_SAMPLE : recipe.comments
  const lookup = recipe.action === "account" ? units : 0
  const pages = units * Math.ceil((recipe.action === "post" ? 1 : recipe.limit) / PER_SEARCH)
  const reads = pages + lookup + posts * Math.ceil(sampled / PER_PAGE)
  const ai = posts * (Number(recipe.after.match) + Number(recipe.after.replies) * sampled)
  const times = schedule.days === "interval" ? HOURS / schedule.every : schedule.times.length
  return { posts, sampled, reads, ai:Math.min(ai, recipe.aiCap), times:schedule.days === "manual" ? 0 : times }
}

function estimate(editor) {
  const { posts, sampled, reads, ai, times } = usage(editor)
  const auto = times && editor.schedule.mode === "collect"
  const daily = auto ? editor.recipe.readCap * times + " 页" : times ? "仅提醒" : "手动"
  const cells = [["基础查询", "约 " + reads + " 页"], ["每天上限", daily], ["每次取帖", posts + " 条"],
    ["评论估算", formatCount(posts * sampled) + " 条"], ["每次 AI 分析", ai + " 次"], ["运行日频次", times ? times + " 次" : "手动"]]
  return `<div class="estimate">${cells.map(([title, value]) => `<span>${title}<strong>${value}</strong></span>`).join("")}
    <small>${reads > editor.recipe.readCap ? '<b class="partial">预计超出单次上限，部分内容可能取不到。</b>' : ""}按搜索每页约 8 至 10 帖、评论每页 20 条估算，全量按每帖 200 条估算。楼中楼另计，实际用量受筛选和分页影响。达到上限即停。</small></div>`
}

function parallelField(recipe) {
  if (!recipe.comments) return ""
  if (!previewMode && !syncedPlans && !planError) return '<span class="meta">正在核对并发设置…</span>'
  if (planError) return '<span class="meta">暂时无法核对并发设置，请先同步</span>'
  if (maxConcurrency < 2) return '<span class="meta">当前宿主按顺序采集，升级后可调整并发</span>'
  const options = Array.from({ length:maxConcurrency }, (_, i) => [i+1, i ? (i+1) + " 路" : "串行"])
  const field = `<select data-field="concurrency">${optionsOf(options, recipe.concurrency || 1)}</select>`
  return toField(previewMode ? "评论并发（仅预览）" : "评论并发", field) + '<small class="parallel-note">不同帖子或评论串可同时查询，同一串按页读取。并发不增加上限，频繁限流时请调低。</small>'
}

function budgetPanel(editor) {
  const pages = choiceField("每次平台查询上限", "readCap", countOptions([10, 30, 50, 100, 200], " 页"))
  const ai = hasAI(editor.recipe) ? choiceField("每次 AI 分析上限", "aiCap", countOptions([5, 10, 20, 50, 100], " 次")) : ""
  return `<section class="budget"><div class="row wrap"><h3 class="grow">用量估算</h3>${pages}${ai}${parallelField(editor.recipe)}</div>
    <div id="estimate">${estimate(editor)}</div></section>`
}

function jobHeader(task) {
  const name = ui.editor.title
  const state = task ? planLabel(task) : "手动运行"
  const lock = !canEdit(task)
  const hint = recovering(task) ? "补采结束后可编辑" : lock ? "暂停并结束运行后可编辑" : HOSTED ? "改动自动保存为草稿" : "仅保存在当前页面"
  const title = `<input id="task-name" aria-label="任务名称" placeholder="${escape(task?.keyword || "任务名称（选填）")}" maxlength="${MAX_WORDS}" value="${escape(name)}" ${lock ? "disabled" : ""}>`
  return `<div class="job-title"><div class="row"><h1>任务设置</h1>${title}<span class="meta">${hint}</span>${taskToggle(task)}</div>
    <div class="row meta wrap"><span>${escape(state)}</span>${task?.plan?.model ? modelCaption(task.plan.model, "已绑定 · ", task.plan.modelChannel) : ""}</div></div>`
}

function jobBar(task) {
  const id = escape(task?.id)
  const on = activePlan(task)?.enabled
  const scheduled = ui.editor.schedule.days !== "manual"
  if (recovering(task)) return '<div class="job-bar row"><span class="meta grow">正在补采单页</span><button data-action="sync" class="outline">同步进度</button></div>'
  if (planUnknown(task)) return `<div class="job-bar row"><span class="meta grow">定时任务待同步</span><button data-action="sync" class="outline">重新同步</button></div>`
  const remove = canEdit(task) ? `<button class="erase" data-erase="${id}" ${task ? "" : "hidden"}>删除任务</button>` : ""
  const save = on ? `<button data-toggle-plan="${id}" class="outline">暂停定时</button>` : '<button data-action="storeTask">保存草稿</button>'
  const enable = scheduled && !on ? '<button class="primary" data-action="enable">启用定时</button>' : ""
  return jobButtons({task, id, remove, save, enable})
}

function jobButtons({task, id, remove, save, enable}) {
  const run = task?.running ? `<button class="outline" data-stop-run="${id}">停止本次运行</button>` :
    `<button class="${enable ? "outline" : "primary"}" data-action="queryNow">${icon("play")} 立即运行一次</button>`
  return `<div class="job-bar row wrap"><button data-action="duplicate">${icon("copy")} 复制一份</button>${remove}<span class="grow"></span>
    ${task?.running ? "" : save}${run}${task?.running ? "" : enable}</div>`
}

function importedTask(task) {
  const name = escape(task.keyword), id = escape(task.id)
  return `<section class="import-note"><h1>${name}</h1><p>文件导入 · ${textDate(task.updated)}</p>
    <h3>已导入 ${taskCount(task.id)} 条帖子</h3><p>原帖、评论、标注和草稿在本地保存。新建任务可持续跟踪关键词、账号或指定帖子。</p>
    <div class="row wrap"><button class="primary" data-task="${id}">查看线索</button><button class="outline" data-action="new">新建采集任务</button>
    <button data-erase="${id}">删除任务</button></div></section>`
}

function refreshTaskSummary() {
  if ($("#estimate")) $("#estimate").innerHTML = estimate(ui.editor)
  if ($("#job-rows")) $("#job-rows").innerHTML = inbox.tasks.map(taskRow).join("")
  // 中文选词可能在按钮按下和松开之间结束，保留正在点击的保存按钮。
  const task = currentTask()
  if (!task) return
  $("#task-name").placeholder = task.keyword
  const remove = $(".job-bar [data-erase]")
  if (remove) {
    remove.dataset.erase = task.id
    remove.hidden = false
  }
}

function tasksView() {
  ui.recoveryDeadline = Math.min(...liveTasks().filter(recovering).map((row) => row.recovery.until))
  if (!ui.editor) newCollection()
  const task = currentTask()
  const edit = task?.source === "import" ? importedTask(task) :
    `<section id="job-form">${jobHeader(task)}<fieldset ${canEdit(task) ? "" : "disabled"}>${editSteps(ui.editor)}${budgetPanel(ui.editor)}</fieldset>
      ${runLog(task)}${jobBar(task)}</section>`
  return `<section class="collections ${ui.mobileJobs ? "jobs-open" : ""}">
    <div class="job-mobile row"><button data-action="taskList">${icon("list")} 任务列表 · ${inbox.tasks.length}</button><span class="grow"></span>
    <button data-action="new">${icon("add")} 新建</button></div>${taskList()}<div class="editor-scroll">${edit}</div></section>`
}
