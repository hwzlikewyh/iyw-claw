const MATCH_LABELS = { hi: "高匹配", mid: "中匹配", lo: "低匹配" }
const MAX_SUGGESTIONS = 6
const MAX_TAG = 30
const MAX_NOTE = 400
const originalFiles = ["dy_videos.json", "dy_comments.json", "annotations.json", "oneshot.json", "replies.json", "hooks.json", "scripts.json"]
const hasKey = (item, key) => !!item && typeof item === "object" && Object.hasOwn(item, key)
const exactField = (item, key) => hasKey(item, key) ? item[key] : undefined
const highIntent = (row) => leadTag(row) === "高意向"

function suggestions(items) {
  return array(items).slice(0, MAX_SUGGESTIONS).filter(Array.isArray).map(([label, content, note]) =>
    [field(label, MAX_TAG), field(content), field(note, MAX_NOTE)]).filter(([label, content]) => label && content)
}

function guideFor(data) {
  if (!data || typeof data !== "object") return undefined
  const notes = [data.role, data.stage, data.signal].map((text) => field(text, MAX_NOTE)).filter(Boolean)
  const guide = { tag: field(data.tag, MAX_TAG), note: field(data.note || notes.join(" · "), MAX_NOTE),
    match: hasKey(MATCH_LABELS, data.match) ? data.match : "", sugs: suggestions(data.sugs), dm: field(data.dm),
    next: field(data.next, MAX_NOTE) }
  const populated = [guide.tag, guide.note, guide.match, guide.sugs.length, guide.dm, guide.next].some(Boolean)
  return populated ? guide : undefined
}

function commentGuide(groups, name) {
  const [notes, replies, oneShot, hooks] = groups.map((index) => exactField(index, name))
  const [tag, note] = array(notes)
  const hook = [hooks?.cat, hooks?.pain, hooks?.cap].map((value) => field(value, MAX_NOTE)).filter(Boolean).join(" · ")
  return guideFor({ tag, note: note || hook, sugs: oneShot ?? replies?.r, next: replies?.next })
}

// v0.6 标注文件以昵称前 14 个字符为键，正文保留全名。重名或前缀冲突时不猜测。
const LEGACY_NICK_SIZE = 14
function commentNames(rows) {
  const lookup = new Map()
  for (const row of rows) {
    const legacy = [...row.nick].slice(0, LEGACY_NICK_SIZE).join("")
    for (const key of new Set([row.nick, legacy])) lookup.set(key, lookup.has(key) ? null : row)
  }
  return lookup
}

function attachGuide(post, files) {
  const get = (key) => exactField(files[key], post.sourceId)
  const annotation = exactField(files["annotations.json"]?.videos, post.sourceId)
  post.guide = guideFor(annotation)
  const groups = [annotation?.notes, get("replies.json"), get("oneshot.json"), get("hooks.json")]
  const names = new Set(groups.flatMap((items) => Object.keys(items || {})).filter((key) => key !== "_tag"))
  const byName = commentNames(post.comments)
  let skipped = 0
  for (const name of names) {
    const row = byName.get(name)
    if (!row?.text || row.nick === "未署名") { skipped++; continue }
    row.guide = commentGuide(groups, name)
  }
  return skipped
}

function advice() {
  const guide = draftOwner()?.guide
  if (!guide) return []
  if (ui.channel === "reply") return guide.sugs
  if (noDm(draftOwner())) return []
  return guide.dm ? [["私信建议", guide.dm]] : []
}

function suggestionText(row, option) {
  if (!option) return ""
  const content = option[1]
  const prefix = row.nick && !content.startsWith("@") ? "@" + row.nick + " " : ""
  return (prefix + content).slice(0, MAX_FIELD)
}

function draftText() {
  const row = draftOwner()
  const receipt = row[receiptKey()]
  return receipt?.text ?? row.drafts[ui.channel] ?? suggestionText(row, advice()[0])
}

function suggestionsView() {
  const options = advice()
  if (!options.length || ui.channel === "dm" || draftOwner()[receiptKey()]) return ""
  const text = draftText()
  const buttons = options.map((option, index) => {
    const active = text === suggestionText(draftOwner(), option)
    return `<button data-suggestion="${index}" ${picked(active)} title="${escape(option[2])}">${escape(option[0])}</button>`
  })
  return `<div class="row wrap advice"><span class="meta">回复建议</span>${buttons.join("")}</div>`
}

async function chooseSuggestion(index) {
  return applySuggestion(advice()[Number(index)])
}

async function applySuggestion(selected) {
  const row = draftOwner()
  if (!selected || row[receiptKey()]) return
  const draft = draftText()
  const manual = draft && !availableAdvice().some((opt) => suggestionText(row, opt) === draft)
  const content = suggestionText(row, selected)
  if (manual && !await ask("替换手写草稿", `<p class="quote">${escape(content)}</p>`, "替换草稿")) return
  if (manual) row[previousKey()] = draft
  row[suggestionKey()] = content
  row.drafts[ui.channel] = content
  changed()
}

const previousKey = () => ui.channel === "dm" ? "previousDm" : "previous"

function restoreDraft() {
  const row = draftOwner()
  if (!row[previousKey()]) return
  row.drafts[ui.channel] = row[previousKey()]
  delete row[previousKey()]
  changed()
}
