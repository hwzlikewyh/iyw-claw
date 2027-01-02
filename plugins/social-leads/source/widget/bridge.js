const HOSTED = true
let previewMode = false
const pending = new Map()
const REQUEST_MS = 220_000
let sequence = 0

function post(message) {
  window.parent.postMessage({ jsonrpc: "2.0", ...message }, "*")
}

function request(method, params) {
  const id = ++sequence
  return new Promise((resolve, reject) => {
    const timeout = setTimeout(() => {
      pending.delete(id)
      reject(Error("未收到宿主确认，请检查结果后再操作"))
    }, params?.name === "iyw_social_read" ? READ_REQUEST_MS : REQUEST_MS)
    pending.set(id, { resolve, reject, timeout })
    post({ method, params, id })
  })
}

async function tool(name, args = {}) {
  const result = await request("tools/call", { name, arguments: args })
  const text = result.content?.find((part) => part.type === "text")?.text
  if (result.isError) throw Error(text || "插件操作失败")
  const data = result.structuredContent ?? (text && JSON.parse(text))
  if (!data) throw Error("宿主未返回可识别的数据")
  return data
}

window.addEventListener("message", ({ source, data }) => {
  if (source !== window.parent || data?.jsonrpc !== "2.0") return
  if (data.method === "ui/resource-teardown") {
    if (ui.reading) {
      const message = "操作进行中，请等待结果保存后再关闭"
      notify(message)
      post({ id: data.id, error: { code: -32000, message } })
      return
    }
    flush().then(() => post({ id: data.id, result: {} }), (error) => {
      post({ id: data.id, error: { code: -32000, message: error.message } })
    })
    return
  }
  const operation = pending.get(data.id)
  if (!operation) return
  clearTimeout(operation.timeout)
  pending.delete(data.id)
  if (data.error) operation.reject(Error(data.error.message))
  else operation.resolve(data.result)
})

async function connect() {
  if (window.parent === window) throw Error("请在原助理中打开插件，连接授权后再读取线索。")
  const host = await request("ui/initialize", {
    protocolVersion: "2026-01-26", appInfo: { name: "iyw-social-leads", version: "1.2.1" },
    appCapabilities: {},
  })
  previewMode = host?.hostInfo?.name === "social-leads-studio"
  if (previewMode && Array.isArray(host.hostInfo.choices)) modelInfo.options = host.hostInfo.choices
  post({ method: "ui/notifications/initialized", params: {} })
  await reload()
}

async function exportInbox() {
  const name = "社媒线索-" + new Date().toISOString().slice(0, 10) + ".json"
  const resource = { uri: "file:///" + encodeURIComponent(name), name, mimeType: "application/json", text: JSON.stringify(exportableInbox()) }
  await request("ui/download-file", { contents: [{ type: "resource", resource }] })
}

// 只有用户点选并确认后才把当前对象的快照发到原会话，附件内容始终作为资料处理。
async function sendReference(text) {
  await request("ui/message", { role: "user", content: [{ type: "text", text }] })
  notify("已提交给当前会话的助手")
}
