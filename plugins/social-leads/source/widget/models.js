const modelInfo = { options: [], current: "", status: "idle", error: "" }
const followSession = "跟随原会话"
const pluginModel = () => inbox.settings?.model || ""
const getChoice = (id) => modelInfo.options.find((item) => item.value === id)
const modelLabel = (id) => getChoice(id)?.name || id || followSession
const choiceType = (id) => id.startsWith("route-group:") ? "路由组" : "模型"
let modelRequest

function modelButton() {
  const id = pluginModel()
  const name = id ? modelLabel(id) : "模型设置"
  const title = id ? "插件默认" + choiceType(id) + " · " + name : "模型设置 · 跟随原会话"
  return `<button class="model-button" data-action="models" aria-label="模型设置" title="${escape(title)}" ${busy()}>
    ${icon("sliders")}<span>${escape(name)}</span></button>`
}

function fetchModels(force = false) {
  if (previewMode) return Promise.resolve()
  if (modelRequest) return modelRequest
  if (!force && modelInfo.status === "ready") return Promise.resolve()
  modelInfo.status = "loading"
  modelRequest = tool("iyw_social_models").then(({ options, current }) => {
    if (!Array.isArray(options)) throw Error("宿主没有返回模型目录")
    Object.assign(modelInfo, { options, current, error: "", status: "ready" })
  }).catch((error) => {
    Object.assign(modelInfo, { options: [], current: "", error: error.message, status: "error" })
  }).finally(() => { modelRequest = null })
  return modelRequest
}

function previewModelStatus() {
  const count = modelInfo.options.length
  if (count) return `本机目录快照 · ${count} 个模型。设置仅在预览中保存，不调用模型。`
  return "本机预览未连接原助理。登录并授权后，可选择账号已启用的模型或路由组。"
}

function modelStatus() {
  if (previewMode) return previewModelStatus()
  if (modelInfo.error) return modelInfo.error
  if (modelInfo.status === "loading") return "正在读取模型和路由组…"
  if (modelInfo.status === "idle") return "可从原助理同步账号已启用的模型和路由组。"
  if (!modelInfo.options.length) return "当前账号没有支持结构化输出的模型或可用路由组。"
  const groups = modelInfo.options.filter((item) => item.kind === "group").length
  return `${modelInfo.options.length - groups} 个可用模型 · ${groups} 个路由组`
}

function modelSelect(id, selected) {
  const option = (value, name) => `<option value="${escape(value)}" ${selected === value ? "selected" : ""}>${escape(name)}</option>`
  const sections = [["model", "模型"], ["group", "路由组"]].map(([type, label]) => {
    const rows = modelInfo.options.filter((item) => item.kind === type).map((item) => option(item.value, item.name))
    return rows.length ? `<optgroup label="${label}">${rows.join("")}</optgroup>` : ""
  }).join("")
  const missing = selected && !getChoice(selected) ? option(selected, "待核对 · " + selected) : ""
  return `<select id="${id}" aria-label="模型或路由组">${option("", "插件默认 · " + modelLabel(pluginModel()))}${missing}${sections}</select>`
}

const modelKinds = { all:"全部", model:"模型", group:"路由组" }

function modelEmpty(query, type) {
  if (query) return "没有匹配的模型或路由组"
  if (type === "all") return ""
  if (modelInfo.status === "loading") return "正在读取…"
  if (previewMode && type === "group") return "本机快照不包含路由组。登录原助理后可选择账号启用的组。"
  return "暂无可用" + modelKinds[type] + "，请核对原助理设置后刷新。"
}

function setupModelFilter(render) {
  const panel = $("#model-filter")
  panel.onclick = (event) => {
    const item = event.target.closest("[data-model-kind]")
    if (!item) return
    for (const button of panel.querySelectorAll("button")) button.setAttribute("aria-pressed", String(button === item))
    $("#model-query").value = ""
    $("#model-list").scrollTop = 0
    render()
  }
}

function modelRows(query, selected, kind) {
  const follow = { name: followSession, value: "", detail: modelInfo.current ? modelLabel(modelInfo.current) : "调用时使用原会话选择" }
  const matches = modelInfo.options.filter((item) => kind === "all" || kind === item.kind)
    .filter((item) => clean(item.name + " " + item.value).includes(query))
  const row = (item) => `<button class="model-row" data-choice="${escape(item.value)}" ${picked(item.value === selected)}>
    ${icon(item.kind === "group" ? "route" : item.value ? "chip" : "link")}<span class="grow"><b>${escape(item.name)}</b>
    <small>${escape(item.detail || item.value)}</small></span>${item.value === selected ? icon("check") : ""}</button>`
  const sections = [["model", "模型"], ["group", "路由组"]].map(([type, label]) => {
    const items = matches.filter((item) => item.kind === type)
    return items.length ? `<h3>${label}</h3>${items.map(row).join("")}` : ""
  }).join("")
  const missing = !sections && modelEmpty(query, kind)
  return (query || kind !== "all" ? "" : row(follow)) + sections + (missing ? `<p class="hint">${missing}</p>` : "")
}

function modelDialog() {
  return `<p class="model-intro">用于 AI 拟回复和新建采集任务。问助手沿用原会话，已启用的定时任务保持原选择。</p>
    <div class="row"><label class="search grow">${icon("search")}<input id="model-query" placeholder="搜索模型或路由组" aria-label="搜索模型或路由组"></label>
    <button class="outline" id="refresh-models" ${previewMode ? "disabled" : ""}>${icon("reload")} 刷新</button></div>
    <div id="model-filter" class="row">${segment("model-kind", modelKinds, "all")}<span id="model-value" class="meta"></span></div>
    <div id="model-list"></div><p role="status" id="model-state" class="meta"></p>
    <div class="model-help">${icon("route")}<div><b>路由组</b> 由原助理按组内策略选择模型和渠道。组不可用时会停止并提示你重选。</div></div>`
}

function restoreModelLabel() {
  if (previewMode || !pluginModel()) return
  void fetchModels().then(() => {
    const button = $(".model-button")
    if (button) button.outerHTML = modelButton()
  })
}

async function modelSettings() {
  let selected = pluginModel()
  const result = ask("插件默认模型", modelDialog(), "保存设置")
  const list = $("#model-list"), search = $("#model-query"), update = $("#refresh-models")
  const render = () => {
    if (!list.isConnected) return
    const kind = $('#model-filter [aria-pressed=true]').dataset.modelKind
    list.innerHTML = modelRows(clean(search.value), selected, kind)
    $("#model-value").textContent = "已选 · " + modelLabel(selected)
    const missing = selected && !getChoice(selected)
    $("#model-state").textContent = missing ? "原选择暂不可用，刷新或重选 · " + selected : modelStatus()
    $("#confirm").disabled = !!missing
    update.disabled = previewMode || !!modelRequest
  }
  const refresh = () => {
    const request = fetchModels(true)
    render()
    request.then(render)
  }
  setupModelFilter(render)
  refresh()
  search.oninput = render
  update.onclick = refresh
  list.onclick = (event) => {
    const button = event.target.closest("[data-choice]")
    if (!button) return
    selected = button.dataset.choice
    render()
  }
  if (!await result) return
  if (pluginModel() !== selected) {
    inbox.settings = { ...inbox.settings, model: selected }
    changed()
    await flush()
  }
  notify("插件默认 · " + modelLabel(selected))
}
