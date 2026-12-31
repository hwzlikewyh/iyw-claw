"use strict"
const frame = document.querySelector("iframe")
const initial = fetch("init").then((response) => response.json())
const originals = new Map()
const REVOKE_MS = 20_000

async function call(name, args) {
  const response = await fetch("rpc", { method: "POST", headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ name, arguments: args }) })
  if (!response.ok) throw Error("本地插件读写失败，请重新打开预览")
  return response.json()
}

// 只在明确提供原版目录、插件从未保存过时，复用包内的导入和合并逻辑。
function emptyInbox(state) {
  return !state.revision && !state.tasks.length && !state.posts.length
}

async function loadInbox() {
  const result = await call("read_lead_inbox", {})
  if (result.isError) return result
  const { data, covers, label } = await initial
  const state = result.structuredContent
  if (data && emptyInbox(state)) {
    const app = frame.contentWindow
    const bundle = app.readOriginal(data)
    if (label) bundle.tasks[0].keyword = label
    const merged = app.mergeImport(bundle)
    const saved = await call("save_lead_inbox", merged)
    if (saved.isError) return saved
    Object.assign(state, merged, saved.structuredContent)
  }
  for (const post of state.posts) {
    if (post.platform !== "douyin" || !covers.includes(post.sourceId)) continue
    originals.set(post.id, post.cover)
    post.cover = "covers/" + post.sourceId + ".jpg"
  }
  return result
}

function restoreCovers(input) {
  for (const post of input.posts) {
    if (originals.has(post.id)) post.cover = originals.get(post.id)
  }
  return input
}

function download(params) {
  const content = params.contents[0].resource
  const state = restoreCovers(JSON.parse(content.text))
  const link = document.createElement("a")
  link.href = URL.createObjectURL(new Blob([JSON.stringify(state)], { type: "application/json" }))
  link.download = content.name
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), REVOKE_MS)
  return {}
}

async function respond({ method, params }) {
  if (method === "ui/initialize") {
    const { choices } = await initial
    return { protocolVersion: params.protocolVersion, hostInfo: { name: "social-leads-studio", choices } }
  }
  if (method === "ui/download-file") return download(params)
  if (method === "ui/open-link" && new URL(params.url).protocol === "https:") {
    window.open(params.url, "_blank", "noopener,noreferrer")
    return {}
  }
  if (method !== "tools/call") throw Error("本机预览未连接助手，请从原助理打开插件后再操作。")
  if (params.name === "read_lead_inbox") return loadInbox()
  if (params.name === "save_lead_inbox") return call(params.name, restoreCovers(params.arguments))
  if (params.name === "iyw_social_suggest") throw Error("本机预览未连接模型。请在原助理内选择模型后再生成建议。")
  throw Error("本机预览未连接网关，请在原助理中登录并确认本次查询。")
}

window.addEventListener("message", async ({ source, origin, data }) => {
  if (origin !== location.origin || source !== frame.contentWindow || data?.jsonrpc !== "2.0" || !data.id) return
  const reply = { jsonrpc: "2.0", id: data.id }
  try { reply.result = await respond(data) }
  catch (error) { reply.error = { code: -32000, message: error.message } }
  source.postMessage(reply, origin)
})
window.addEventListener("beforeunload", (event) => {
  const status = frame.contentDocument?.querySelector("#status")
  if (!status || status.textContent === "已保存") return
  event.preventDefault()
  event.returnValue = true
})
frame.src = "app"
