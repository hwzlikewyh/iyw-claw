const pluginChannel = () => inbox.settings?.modelChannel || ""
const channelList = (model) => getChoice(model)?.channels || []
const findChannel = (model, channel) => channelList(model).find((entry) => entry.id === channel)
const groupModel = (id) => id?.startsWith("route-group:")

function channelText(entry) {
  const rate = Number.isFinite(entry.multiplier) ? entry.multiplier + "×" : ""
  const latency = entry.latencyMs > 0 ? entry.latencyMs + " ms" : ""
  const health = entry.status === "warn" ? "波动" : ""
  return [entry.name, rate, latency, health].filter(Boolean).join(" · ")
}

function channelLabel(id, channel) {
  if (groupModel(id)) return "按组内策略选择"
  if (!channel) return "自动选择"
  const match = findChannel(id, channel)
  if (match) return match.name
  return modelInfo.status === "ready" ? "原渠道不可用" : "等待核对渠道"
}

function channelProblem(model, channel) {
  if (model && !getChoice(model)) return "所选模型或路由组不可用，请刷新或重选。"
  if (channel && !findChannel(model, channel)) return "原渠道不可用，请重新选择渠道。"
  return ""
}

function requestedRoute(model, channel) {
  const requestedModel = model || pluginModel()
  const requestedChannel = model ? channel : pluginChannel()
  if (!requestedChannel) return { requestedModel }
  const problem = channelProblem(requestedModel, requestedChannel)
  if (problem) throw Error(problem)
  return { requestedModel, requestedChannel }
}

function channelOptions(model, channel) {
  const choices = channelList(model).map((entry) => [entry.id, channelText(entry)])
  const missing = channel && !findChannel(model, channel)
  const unavailable = missing ? `<option value="${escape(channel)}" disabled selected>原渠道不可用，请重选</option>` : ""
  return unavailable + optionsOf([["", "自动选择"], ...choices], channel || "")
}

function channelField(place, model, channel) {
  const inherited = place !== "default" && !model
  const id = model || (inherited ? pluginModel() : "") || modelInfo.current
  const current = inherited ? pluginChannel() : channel
  const choice = getChoice(id)
  const caption = inherited ? "插件默认 · " : ""
  const manual = model && !groupModel(model) && (channelList(model).length > 0 || current)
  const fixed = caption + channelLabel(id, current)
  const control = manual ? `<select id="${place}-channel" ${place === "task" ? 'data-field="modelChannel"' : ""}>
    ${channelOptions(id, current)}</select>` : `<span class="route-fixed">${escape(fixed)}</span>`
  let hint = ""
  if (!model && !groupModel(id)) hint = "指定模型后可单独选择渠道"
  else if (choice?.kind === "model" && !manual) hint = Array.isArray(choice.channels) ? "这个模型暂未开放手选渠道" : "升级原助理后可指定渠道"
  const problem = modelInfo.status === "ready" ? channelProblem(id, current) : ""
  const note = problem || hint
  return `<div class="channel-field"><label class="job-field"><span>模型渠道</span>${control}</label>
    ${note ? `<small class="${problem ? "failure" : "meta"}">${escape(note)}</small>` : ""}</div>`
}
