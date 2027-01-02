const modelInfo = { options: [], current: "", status: "idle", error: "" }
const followSession = "跟随原会话"
const pluginModel = () => inbox.settings?.model || ""
const getChoice = (id) => modelInfo.options.find((item) => item.value === id)
const choiceType = (id) => id.startsWith("route-group:") ? "路由组" : "模型"
let modelRequest

function modelButton() {
  const id = pluginModel()
  const name = id ? modelLabel(id) : "模型设置"
  const title = id ? "插件默认" + choiceType(id) + " · " + name + " · " + channelLabel(id, pluginChannel()) : "模型设置 · 跟随原会话"
  return `<button class="model-button" data-action="models" aria-label="模型设置" title="${escape(title)}" ${busy()}>
    ${id ? modelMark(id) : icon("sliders")}<span>${escape(name)}</span></button>`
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

function modelName(item) {
  const name = item?.name?.trim()
  if (name && name !== item.value && !/^route-group:/iu.test(name)) return name
  return item?.kind === "group" ? "未命名路由组" : "未命名模型"
}

function modelLabel(id) {
  if (!id) return followSession
  const item = getChoice(id)
  if (item) return modelName(item)
  return modelInfo.status === "ready" ? "原选择已不可用" : "等待核对模型"
}

function modelMark(id) {
  const item = getChoice(id)
  if (item?.icon && /^data:image\/png;base64,[a-z0-9+/=]+$/iu.test(item.icon)) {
    return `<img class="model-logo" src="${item.icon}" alt="" width="20" height="20">`
  }
  return icon(!id ? "link" : choiceType(id) === "路由组" ? "route" : "chip")
}

function modelCaption(id, prefix = "", channel = "") {
  const suffix = channel ? " · " + channelLabel(id, channel) : ""
  return `<span class="model-caption">${modelMark(id)}<span>${escape(prefix + modelLabel(id) + suffix)}</span></span>`
}

function modelSelect(id, selected) {
  const label = modelCaption(selected || pluginModel(), selected ? "" : "插件默认 · ")
  return `<button type="button" id="${id}" value="${escape(selected)}" class="model-select" aria-haspopup="dialog"
    aria-label="选择模型或路由组" data-picker>${label}${icon("next")}</button>`
}

function chooseModel(button, value) {
  if (button.value === value) return
  const id = button.id
  button.outerHTML = modelSelect(id, value)
  const updated = $("#" + id)
  if (id === "task-model") {
    editField(updated)
    refreshModelField()
  } else {
    $("#single-route").innerHTML = channelField("single", value, "")
  }
  $("#" + id).focus({ preventScroll:true })
}

async function openPicker(button) {
  const owner = button.closest("#task-model-panel")
  await fetchModels()
  if (!button.isConnected && owner?.isConnected) button = owner.querySelector("[data-picker]")
  if (!button?.isConnected || button.matches(":disabled") || $(".model-picker")) return
  const menu = document.createElement("dialog")
  menu.className = "model-picker"
  menu.setAttribute("aria-label", "选择模型或路由组")
  menu.innerHTML = `<div class="row"><label class="search grow">${icon("search")}<input placeholder="搜索模型或路由组" aria-label="搜索模型或路由组"></label>
    <button type="button" data-close-picker>取消</button></div><div class="model-scroll"></div>`
  const search = menu.querySelector("input"), list = menu.querySelector(".model-scroll")
  const render = () => { list.innerHTML = modelRows(clean(search.value), button.value, "all", true) }
  search.oninput = render
  menu.onclose = () => menu.remove()
  menu.onclick = (event) => {
    const target = event.target.closest("button")
    if (!target) return
    menu.close()
    if (button.isConnected && target.hasAttribute("data-choice")) chooseModel(button, target.dataset.choice)
  }
  document.body.append(menu)
  render()
  menu.showModal()
  search.focus({ preventScroll:true })
}

document.addEventListener("click", ({ target }) => {
  const button = target.closest("[data-picker]")
  if (button && !button.matches(":disabled") && !ui.reading) openPicker(button)
})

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

function modelRows(query, selected, kind, useDefault = false) {
  const inherited = useDefault ? pluginModel() : modelInfo.current
  const follow = { name:useDefault ? "插件默认" : followSession, value:"", detail:inherited ? modelLabel(inherited) : useDefault ? followSession : "" }
  const matches = modelInfo.options.filter((item) => kind === "all" || kind === item.kind)
    .filter((item) => clean(modelName(item)).includes(query))
  const row = (item) => `<button class="model-row" data-choice="${escape(item.value)}" ${picked(item.value === selected)}>
    ${modelMark(item.value || inherited)}<span class="grow"><b>${escape(modelName(item))}</b>
    ${item.detail ? `<small>${escape(item.detail)}</small>` : ""}</span>${item.value === selected ? icon("check") : ""}</button>`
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
    <div id="model-list"></div><div id="default-route"></div><p role="status" id="model-state" class="meta"></p>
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
  let selected = pluginModel(), channel = pluginChannel()
  const result = ask("插件默认模型", modelDialog(), "保存设置")
  const list = $("#model-list"), search = $("#model-query"), update = $("#refresh-models")
  const render = () => {
    if (!list.isConnected) return
    const kind = $('#model-filter [aria-pressed=true]').dataset.modelKind
    list.innerHTML = modelRows(clean(search.value), selected, kind)
    $("#model-value").innerHTML = modelCaption(selected, "已选 · ")
    $("#default-route").innerHTML = channelField("default", selected, channel)
    const missing = channelProblem(selected, channel)
    $("#model-state").textContent = modelStatus()
    $("#confirm").disabled = !!missing || (!!selected && !!modelRequest)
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
    if (button.dataset.choice !== selected) channel = ""
    selected = button.dataset.choice
    render()
  }
  $("#default-route").onchange = ({ target }) => {
    channel = target.value
    render()
    $("#default-channel")?.focus({ preventScroll:true })
  }
  if (!await result) return
  if (channelProblem(selected, channel)) return
  if (pluginModel() !== selected || pluginChannel() !== channel) {
    inbox.settings = { ...inbox.settings, model:selected, modelChannel:channel }
    changed()
    await flush()
  }
  notify("插件默认 · " + modelLabel(selected) + " · " + channelLabel(selected, channel))
}
