const HOSTED = false
const previewMode = true
let saved = { revision: 0, tasks: [], posts: [] }
let backedUp = 0

async function connect() {
  if (location.hash === "#sources") ui.view = "tasks"
  await reload()
  window.addEventListener("beforeunload", (event) => {
    if (changes === stored && backedUp === inbox.revision) return
    event.preventDefault()
    event.returnValue = true
  })
}

async function tool(name, state) {
  if (name === "read_lead_inbox") return structuredClone(saved)
  if (name !== "save_lead_inbox") throw Error("离线预览不连接网关。请在原助理中确认查询。")
  if (state.revision !== saved.revision) throw Error("页面已更新，请先导出备份")
  if (new Blob([JSON.stringify(state)]).size > MAX_FILE) throw Error("记录已超过 6 MB，请整理后导出")
  saved = structuredClone(state)
  saved.revision++
  return { revision: saved.revision }
}

async function request(method, { url }) {
  if (method !== "ui/open-link" || !url?.startsWith("https://")) throw Error("不支持此操作")
  window.open(url, "_blank", "noopener,noreferrer")
}

async function exportInbox() {
  if (!saveError) await flush()
  const blob = new Blob([JSON.stringify(exportableInbox())], { type: "application/json" })
  const link = document.createElement("a")
  link.download = "社媒线索-" + new Date().toISOString().slice(0, 10) + ".json"
  link.href = URL.createObjectURL(blob)
  link.click()
  backedUp = inbox.revision
  const DOWNLOAD_DELAY_MS = 30_000
  setTimeout(() => URL.revokeObjectURL(link.href), DOWNLOAD_DELAY_MS)
}
