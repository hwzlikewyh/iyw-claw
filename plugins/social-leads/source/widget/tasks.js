
const sourceNames = { douyin:"抖音", xiaohongshu:"小红书", wechat:"视频号", mp:"公众号", index:"抖音指数" }
const optionsOf = (options, value) => options.map(([key, label]) =>
  `<option value="${escape(key)}" ${key === value ? "selected" : ""}>${escape(label)}</option>`).join("")
const countOptions = (values, unit) => values.map((n) => [n, n + unit])
const toField = (label, control) => `<label class="job-field"><span>${label}</span>${control}</label>`
const choiceField = (name, key, options) => toField(name, `<select data-field="${key}">${optionsOf(options, byKey(key))}</select>`)
const quantity = (label, key) => toField(label, `<input data-field="${key}" type="number" min="0" max="${MAX_FILTER}" value="${byKey(key)}">`)

const STEP_NAMES = ["", "采集平台", "采集对象", "筛选条件", "评论范围", "运行时间", "采集后处理"]
function step(number, hint, content) {
  return `<section class="job-step" id="step-${number}"><span class="step-number">${number}</span><div>
    <h3>${STEP_NAMES[number]}</h3><p class="meta">${hint}</p>${content}</div></section>`
}

function platformStep(recipe) {
  const buttons = Object.entries(sourceNames).map(([key, name]) => `<button data-source="${key}" ${picked(taskSource(recipe) === key)}>
    <span class="source-logo ${key}">${icon(key)}</span>${name}</button>`).join("")
  const hint = previewMode ? "本机预览可先设置任务。连接原助理后，按账号权限查询。" : "选一个平台。首次查询前，原助理会核对可用工具和用量。"
  return step(1, hint, `<div class="platform-buttons row wrap">${buttons}</div>`)
}

function tagList(name, items) {
  return items.map((text, index) => `<span class="job-tag ${name}"><span title="${escape(text)}">${escape(text)}</span>
    <button data-rm-tag="${name}:${index}" aria-label="移除${escape(text)}">${icon("close")}</button></span>`).join("")
}

function termBox(key, name, placeholder) {
  const input = ui.editor.input[key] || ""
  return `<div class="job-field term-field"><label for="${KEY_IDS[key]}">${name}</label>
    <div class="term-box">${tagList(key, byKey(key))}<input id="${KEY_IDS[key]}" data-term="${key}" maxlength="${URL_LIMIT}"
      placeholder="${placeholder}" value="${escape(input)}"><button data-commit-term="${key}" aria-label="添加${name}">${icon("add")}</button></div></div>`
}

function modePicker(recipe) {
  if (recipe.action === "index") return ""
  const options = [["search", "按关键词找内容"], ["account", "查看账号的新作品"], ["post", "跟进已知的帖子"]]
  return `<div class="target-modes">${options.map(([key, hint]) => `<button data-kind="${key}" ${picked(recipe.action === key)}>
    ${icon(key === "post" ? "link" : key)}<span><b>${sourceActions[key]}</b><small>${hint}</small></span></button>`).join("")}</div>`
}

function accountHelp(platform) {
  if (platform === "wechat") return ["输入以 @finder 结尾的视频号标识", "也可以粘贴包含该标识的主页链接。暂不支持昵称和短号，单条视频请选「指定帖子」。"]
  if (platform === "xiaohongshu") return ["输入主页链接、用户 ID 或完整昵称", "建议使用主页链接或 24 位用户 ID，按昵称只跟踪唯一同名账号。"]
  if (platform === "mp") return ["输入 gh_ 开头的公众号标识或完整名称", "优先使用公众号原始标识。只跟进一篇文章时，请选「指定帖子」。"]
  if (platform === "douyin") return ["输入抖音号、昵称或完整主页链接", "英文、数字和符号组合按抖音号精确查找，可以带 @。同名或纯英文昵称请用主页链接。"]
  return ["输入完整昵称、主页链接或 @账号标识", "按昵称只跟踪唯一同名账号。重名时请用主页或 @账号标识。"]
}

function targetStep(recipe) {
  const account = recipe.action === "account"
  const post = recipe.action === "post"
  const labels = { search:"关键词", index:"指数关键词", account:"要跟踪的账号", post:"帖子链接" }
  const [example, lookup] = accountHelp(recipe.platform)
  const placeholder = account ? example : post ? "粘贴原帖的 HTTPS 分享链接" : "例如 工厂老板做外贸"
  const hint = account ? lookup : "回车、逗号或点加号添加，每组最多 10 项。保存时会一起添加输入框里的内容。"
  const exclude = account || post ? "" : termBox("exclude", "排除词", "例如 招聘、培训课")
  return step(2, hint, modePicker(recipe) + termBox("targets", labels[recipe.action], placeholder) + exclude)
}

function filterStep(recipe) {
  if (recipe.action === "post") return step(3, "只读取指定帖子，跳过发布时间、点赞和评论数筛选。", "")
  const days = [[0, "不限时间"], ...[1, 3, 7, 15, 30].map((n) => [n, "近 " + n + " 天"])]
  const title = recipe.action === "account" ? "每个账号查看" : "每个关键词查看"
  if (recipe.action === "index" && !recipe.minComments) return step(3, "指数列表没有评论总数。首次采集建议不限时间和点赞数。",
    `<div class="job-fields">${choiceField("发布时间", "days", days)}${quantity("点赞至少", "minLikes")}${choiceField(title, "limit", countOptions([5, 10, 20, 30, 50], " 条"))}</div>`)
  const fields = [choiceField("发布时间", "days", days), quantity("点赞至少", "minLikes"), quantity("评论至少", "minComments"),
    choiceField(title, "limit", countOptions([5, 10, 20, 30, 50], " 条"))]
  const note = recipe.action === "index" ? "指数不提供评论总数，请把评论至少改为 0 再采集。" : "先按平台顺序读取，再筛选。想保留缺少日期或互动数的帖子，可选“不限时间”并把下限设为 0。"
  return step(3, note, `<div class="job-fields">${fields.join("")}</div>`)
}

function flag(key, label, hint = "") {
  const recipe = ui.editor.recipe
  const disabled = { preferred:!recipe.after.match, replies:!recipe.comments, notify:!recipe.after.replies, sub:!recipe.comments }[key]
  const on = key === "sub" ? recipe.sub : recipe.after[key]
  return `<button class="job-flag" data-after="${key}" role="switch" aria-checked="${on}" ${disabled ? "disabled" : ""}>
    <i class="toggle"></i><span>${label} <small>${hint}</small></span></button>`
}

function commentStep(recipe) {
  const options = [[0, "只采集帖子"], ...countOptions([20, 50, 100, 200], " 条"), [MAX_COMMENTS, "全量 · 最多 1,200 条"]]
  const field = choiceField("主评论条数", "comments", options)
  const hint = recipe.comments === MAX_COMMENTS ? "按平台顺序翻页，含楼中楼每帖最多 1,200 条，到最后一页或本次查询上限时停止。" : "按平台顺序读取主评论。楼中楼另取，合计每帖最多 1,200 条，翻页也会消耗额度。"
  return step(4, hint, `<div class="comment-limits">${field}${flag("sub", "包含楼中楼", "读取可用的评论回复")}</div>`)
}

function segment(key, entries, selected) {
  return `<div class="switch wrap">${Object.entries(entries).map(([value, label]) =>
    `<button data-${key}="${value}" ${picked(selected === value)}>${label}</button>`).join("")}</div>`
}

function scheduleTimes(schedule) {
  if (schedule.days === "interval") {
    const options = [1, 2, 3, 4, 6, 8, 12].map((n) => [n, "每 " + n + " 小时"])
    return `<div class="row wrap job-times"><select id="interval-hours" aria-label="间隔小时">${optionsOf(options, schedule.every)}</select>
      <span class="meta">从 00:00 起，每天 ${HOURS / schedule.every} 次</span></div>`
  }
  return `<div class="row wrap job-times">${tagList("time", schedule.times)}
    <input type="time" id="new-time" aria-label="新时间" value="${escape(ui.editor.input.time ?? "12:00")}">
    <button class="outline" data-action="addTime">${icon("add")} 添加时间</button></div>`
}

function scheduleStep(schedule) {
  const days = { ...dayLabels }
  if (schedule.days !== "monday") delete days.monday
  const choices = segment("cadence", days, schedule.days)
  const hint = "按本机时区执行 · " + escape(zone)
  if (schedule.days === "manual") return step(5, hint, choices + '<p class="hint">只在点击“立即运行一次”并确认后采集。</p>')
  const mode = segment("execution", { remind:"到点提醒", collect:"自动采集" }, schedule.mode)
  const description = schedule.mode === "remind" ? "到点提醒，确认后才查询" : "授权后由原助理在后台执行"
  const next = `<span class="meta">${description} · 预计下次 ${escape(nextSlot(schedule))}</span>`
  return step(5, hint, choices + scheduleTimes(schedule) + `<div class="row wrap execution">${mode}${next}</div>`)
}

function refreshModelField() {
  const panel = $("#task-model-panel")
  if (panel) panel.innerHTML = taskModelField(ui.editor.recipe)
}

function taskModelField(recipe) {
  const plan = activePlan(currentTask())
  const bound = plan?.enabled && plan.model ? plan : recipe
  return `<div class="row wrap model-field">${toField("生成模型或路由组", modelSelect("task-model", bound.model))}
    ${channelField("task", bound.model, bound.modelChannel)}
    <button class="outline" data-action="pullModels" ${previewMode ? "disabled" : ""}>${icon("reload")} 从原助理刷新</button></div>
    <p class="hint">${escape(modelStatus())}</p>`
}

function afterStep(recipe) {
  const flags = [flag("match", "自动判断帖子匹配度"), flag("preferred", "只推高、中匹配", "低匹配和待判断留在稍后跟进"),
    flag("replies", "逐条生成接话建议", "先选择评论条数，优先分析含意向词的评论"),
    flag("dedup", "去重", "已处理过的帖子不再推送"), flag("notify", "高意向评论提醒", "在插件中显示提醒")]
  const note = `<textarea rows="2" maxlength="${GOAL_LIMIT}" data-field="goal" placeholder="描述你的业务和想寻找的线索">${escape(recipe.goal)}</textarea>`
  return step(6, "AI 分析按次消耗模型额度。定时任务启用时记录所选模型或组，修改插件默认值不会影响已启用任务。",
    `<div class="job-flags">${flags.join("")}</div><div id="task-model-panel">${taskModelField(recipe)}</div>
      ${toField("业务说明 · 仅启用 AI 时提交", note)}${referencePanel(recipe)}`)
}

function editSteps(editor) {
  const { recipe, schedule } = editor
  return platformStep(recipe) + targetStep(recipe) + filterStep(recipe) + commentStep(recipe) + scheduleStep(schedule) + afterStep(recipe)
}
