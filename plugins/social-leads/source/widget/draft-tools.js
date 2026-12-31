const SEND_LIMIT = 30
const LENGTH_HINT = { reply:80, dm:150 }
const recentTargets = new Map()
const draftChecks = [
  [/微信|vx|v信|wx|加我|加V|电话|手机号|二维码|https?:\/\//iu, "含站外联系方式或链接，请留意平台规则"],
  [/肯定|一定|绝对|保证|第一|最好|100%/u, "含绝对化说法，确认是否有依据"],
  [/报价|单价|包邮|交期|\d+\s*(元|块|美金|刀)|\d+\s*天(发货|交货|出货)/u, "涉及价格或交期，请确认能兑现"],
]
const suggestionKey = () => ui.channel === "dm" ? "dmBase" : "replyBase"
const noDm = (row) => ui.channel === "dm" && /^（.*(?:不建议|不适合|暂不)/u.test(row.guide?.dm || "")
const baseline = (row) => row[suggestionKey()] || suggestionText(row, advice()[0])
const hasChanges = (row, text) => !row[receiptKey()] && text !== baseline(row)
const markedCount = () => inbox.posts.reduce((sum, post) => sum + sentRows(post).length, 0)

function issuesFor(text) {
  const issues = draftChecks.filter(([rule]) => rule.test(text)).map(([, label]) => label)
  const max = LENGTH_HINT[ui.channel]
  if (text.length > max) issues.push("建议精简到 " + max + " 字以内")
  if (noDm(draftOwner())) issues.push("现有标注不建议私信该作者，可先公开交流")
  return issues
}

function draftHint(row, text) {
  if (row[receiptKey()]) return ""
  const hints = issuesFor(text)
  return hints.length ? `<span>${escape(hints.join(" · "))}</span>` : ""
}

function letterCount(row, text) {
  return text.length + " 字" + (hasChanges(row, text) ? " · 已修改" : "")
}

function resetSuggestion() {
  const row = draftOwner()
  const draft = draftText()
  if (!baseline(row) || !hasChanges(row, draft)) return
  if (draft.trim()) row[previousKey()] = draft
  row.drafts[ui.channel] = baseline(row)
  changed()
  notify("已还原建议，可撤销替换")
}

async function confirmSent() {
  const value = draftText().trim()
  if (!value) throw Error("请先填写草稿")
  if (markedCount() >= SEND_LIMIT) throw Error("本地发送记录已达 30 条上限，可在复盘中核对标记")
  const warnings = issuesFor(value).map((item) => `<p class="draft-hint">${escape(item)}</p>`).join("")
  const text = `<p>已在原平台手动发出这条内容？这里只保存本地标记。</p>${warnings}
    <p class="quote">${escape(value)}</p><p class="meta">本地发送记录 ${markedCount()} / ${SEND_LIMIT}</p>`
  if (await ask("标记已发", text, "已手动发送")) markSent()
}

function threadFilter(row, mode) {
  if (mode === "hot") return !!row.hot
  if (mode === "lead") return !!(row.guide?.note || threadAdvice(row).length || (!row.guide && intent(row)))
  return true
}

function commentTabs(post) {
  if (!post.comments.length) return ""
  const groups = [["all", "全部"], ["lead", "值得接话"], ["hot", "热评"]]
  const rows = groups.map(([mode, name]) => {
    const count = post.comments.filter((row) => !row.parent && threadFilter(row, mode)).length
    return `<button data-comment-filter="${mode}" ${picked(ui.commentFilter === mode)}>${name} ${count}</button>`
  }).join("")
  return `<div class="row wrap comment-tabs"><div class="switch">${rows}</div><span class="meta">已读取 ${threadCount(post)} 条主评论 · ${post.comments.length - threadCount(post)} 条楼中楼</span></div>`
}

const threadAdvice = (row) => [...(row.guide?.sugs || []), ...(aiGuide(row)?.sugs || [])]
const threadNote = (row) => row.guide?.next || aiGuide(row)?.note

function threadDetails(row) {
  const options = threadAdvice(row)
  const note = threadNote(row)
  if (!options.length && !note) return ""
  const buttons = options.map(([label, text], i) => `<button class="line-choice" data-reply="${escape(row.id)}" data-variant="${i}">
    <b>${escape(label)}</b><span>${escape(text)}</span></button>`).join("")
  const next = note ? `<p class="meta">${escape(note)}</p>` : ""
  return `<details class="thread-options" ${ui.commentFilter === "lead" ? "open" : ""}><summary>${options.length ? options.length + " 条建议与跟进提示" : "跟进提示"}</summary>${buttons}${next}</details>`
}

async function chooseThread(id, data) {
  selectRecipient(id)
  await applySuggestion(availableAdvice()[Number(data.variant)])
}

function skipShortcut(event) {
  if (event.isComposing || event.altKey || event.ctrlKey || event.metaKey) return true
  return ui.view !== "inbox" || ui.reading || ui.loading || $("#sheet").open || !current()
}

function openFirstMatch() {
  const first = listPosts()[0]
  if (!first) return notify("没有找到匹配的线索")
  events.post(first.id)
  draw()
  $("#detail")?.scrollTo(0, 0)
  $("#draft")?.focus({ preventScroll:true })
}

function moveShortcut(key) {
  movePost(key === "j" ? 1 : -1)
  draw()
  $("#detail")?.scrollTo(0, 0)
  $(".post-row[aria-pressed=true]")?.scrollIntoView({ block:"nearest" })
}

document.addEventListener("keydown", (event) => {
  if (skipShortcut(event)) return
  const key = event.key.toLowerCase()
  if (key === "enter" && event.target.id === "query") return openFirstMatch()
  if (/TEXTAREA|INPUT|SELECT/u.test(event.target.tagName)) return
  if (["j", "k"].includes(key)) return moveShortcut(key)
  if (/^[123]$/u.test(key) && ui.channel === "reply") {
    void applySuggestion(availableAdvice()[Number(key) - 1]).then(draw).catch(handleError)
  }
})
