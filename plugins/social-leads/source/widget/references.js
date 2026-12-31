const REF_LIMIT = 1200
const LIBRARY_LIMIT = 600
const categories = { script:"话术教练", doc:"知识库摘录", graph:"图谱线索" }
const library = () => inbox.settings?.library || []
const notePart = (text) => field(text, MAX_NOTE)
const joined = (...parts) => parts.map(notePart).filter(Boolean).join(" · ")

function originalRefs(files) {
  const content = files["scripts.json"] || {}
  const scripts = array(content.scripts).map((entry) => ({ kind:"script", label:notePart(entry.name),
    text:joined(entry.when, entry.tpl, entry.note), source:notePart(entry.src) }))
  const excerpts = array(content.caps).map((entry) => ({ kind:"doc", label:notePart(entry.name),
    text:joined(entry.desc, entry.doc), source:notePart(entry.doc) }))
  const links = Object.values(files["hooks.json"] || {}).flatMap((group) => Object.values(group || {}))
  const graph = links.filter((entry) => entry?.cat && entry?.pain).map((entry) => ({ kind:"graph", label:joined(entry.cat, entry.pain),
    text:joined(entry.cat, entry.pain, entry.cap), source:"", cat:notePart(entry.cat), pain:notePart(entry.pain) }))
  return [...scripts, ...excerpts, ...graph].filter((entry) => entry.text && entry.label)
}

function mergeReferences(refs) {
  const rows = [...library(), ...(refs || [])]
  const records = new Map(rows.map((row) => [row.kind + ":" + row.text, row]))
  if (records.size > LIBRARY_LIMIT) throw Error("本地参考资料超过 600 条，请缩小导入范围")
  return { ...inbox.settings, library:[...records.values()] }
}

function refSummary() {
  const rows = library()
  if (!rows.length) return "可导入话术教练、知识库摘录和图谱线索"
  const scripts = rows.filter((entry) => entry.kind === "script").length
  const docs = rows.filter((entry) => entry.kind === "doc").length
  const groups = new Set(rows.map((entry) => entry.cat).filter(Boolean)).size
  const needs = new Set(rows.map((entry) => entry.pain).filter(Boolean)).size
  return `话术教练 ${scripts} 条 · 知识库摘录 ${docs} 条 · 图谱 ${groups} 个品类 / ${needs} 个痛点`
}

function refSelect(id) {
  const groups = Object.entries(categories).map(([key, label]) => {
    const options = library().map((entry, i) => entry.kind === key ? `<option value="${i}">${escape(entry.label)}</option>` : "").join("")
    return options ? `<optgroup label="${label}">${options}</optgroup>` : ""
  }).join("")
  if (!groups) return ""
  return `<div class="row"><select id="${id}-ref" aria-label="选择本地参考资料"><option value="">选择参考资料</option>${groups}</select>
    <button type="button" class="outline" data-fill-ref="${id}">加入</button></div>`
}

function referencePanel(recipe) {
  const id = recipe ? "task" : "single"
  const data = recipe ? 'data-field="reference"' : ""
  return `<details class="reference-panel" ${recipe?.reference ? "open" : ""}><summary>${escape(refSummary())}</summary>
    <p>只提交下方选中的摘录，可编辑。其他本地资料不会发送。需要检索已授权的完整资料时使用“问助手”。</p>
    ${refSelect(id)}<textarea rows="3" ${data} id="${id}-reference" maxlength="${REF_LIMIT}" aria-label="提交给模型的参考资料"
    placeholder="选择资料加入，或粘贴可供模型参考的业务信息">${escape(recipe?.reference || "")}</textarea></details>`
}

function addReference(key) {
  const picker = document.getElementById(key + "-ref")
  const field = document.getElementById(key + "-reference")
  const entry = library()[picker.value]
  if (!entry) return picker.focus()
  const next = [field.value.trim(), entry.text].filter(Boolean).join("\n")
  if (next.length > REF_LIMIT) { field.setCustomValidity("请先精简资料，最多 1200 字"); field.reportValidity(); field.setCustomValidity(""); return }
  field.value = next
  if (key === "task") editField(field)
  picker.value = ""
  field.focus()
}
