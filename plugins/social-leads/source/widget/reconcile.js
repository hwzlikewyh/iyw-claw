// 后台采集和页面编辑共用同一账号文件。只有两边编辑不同字段时才合并，否则保留本地草稿让用户决定。
let savedSnapshot
const sameValue = (a, b) => JSON.stringify(a) === JSON.stringify(b)
const recordValue = (value) => value && typeof value === "object" && !Array.isArray(value)
const conflict = () => { throw Error("另一窗口修改了同一份内容，请先导出当前草稿，再重新载入") }
const entityList = (items) => Array.isArray(items) && items.every((row) => recordValue(row) && typeof row.id === "string")
const mapRows = (items) => new Map(items.map((row) => [row.id, row]))

function rememberInbox(data) {
  savedSnapshot = structuredClone(data)
  return data
}

function mergeRows([base, local, fresh]) {
  const [oldRows, myRows, newRows] = [base, local, fresh].map(mapRows)
  const ids = new Set([...myRows.keys(), ...newRows.keys()])
  const merged = []
  for (const id of ids) {
    const row = mergeValue("", [oldRows.get(id), myRows.get(id), newRows.get(id)])
    if (row !== undefined) merged.push(row)
  }
  return merged
}

function mergeObject(values) {
  const output = Object.create(null)
  const keys = new Set(values.flatMap(Object.keys))
  for (const key of keys) {
    const value = mergeValue(key, values.map((v) => Object.hasOwn(v, key) ? v[key] : undefined))
    if (value !== undefined) output[key] = value
  }
  return output
}

function mergeValue(key, values) {
  const [base, local, fresh] = values
  if (sameValue(base, local)) return fresh
  if (sameValue(base, fresh) || sameValue(local, fresh)) return local
  if (key === "updated" && values.every(Number.isSafeInteger)) return Math.max(local, fresh)
  if (["plan", "recipe", "schedule", "running", "recovery"].includes(key)) return conflict()
  if (values.every(recordValue)) return mergeObject(values)
  if (["comments", "tasks", "posts"].includes(key) && values.every(entityList)) return mergeRows(values)
  return conflict()
}

function refreshAfterMerge() {
  if (ui.view === "tasks" && ui.editing) editCollection(ui.editing)
  if (ui.reading || $("#sheet").open) return
  draw()
}

async function reconcileInbox() {
  const latest = await tool("read_lead_inbox")
  if (!savedSnapshot || latest.revision <= inbox.revision) return conflict()
  const merged = mergeObject([savedSnapshot, inbox, latest])
  rememberInbox(latest)
  inbox = structuredClone(merged)
  refreshAfterMerge()
}

async function writeSnapshot(data) {
  try { return await tool("save_lead_inbox", data) }
  catch (error) {
    if (!error.message.includes("另一窗口已更新线索")) throw error
    await reconcileInbox()
    return null
  }
}
