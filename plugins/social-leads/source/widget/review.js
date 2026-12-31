function sentRows(post) {
  const entries = []
  for (const row of [post, ...post.comments]) {
    if (row.sent) entries.push({ post, row, receipt: row.sent, label: row === post ? "评论原帖" : "回复评论" })
  }
  if (post.dmSent) entries.push({ post, row: post, receipt: post.dmSent, label: "私信作者" })
  return entries
}

function reviewCards(sent) {
  const adopted = sent.filter((entry) => entry.receipt.original).length
  const rate = sent.length ? Math.round(100 * adopted / sent.length) + "%" : "—"
  const later = inbox.posts.filter((post) => post.state === "later").length
  const cards = [["已标记发送", sent.length, "评论 + 私信"], ["待跟进", later, "已标记，待手动跟进"], ["采纳原建议", rate, "发送记录中原样使用建议的比例"]]
  return `<div class="counters">${cards.map(([name, value, note]) =>
    `<div>${name}<strong>${value}</strong><span class="meta">${note}</span></div>`).join("")}</div>`
}

function reviewTime(at) {
  if (!at) return "—"
  const stamp = new Date(at)
  const today = stamp.toDateString() === new Date().toDateString()
  return today ? stamp.toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit", hour12: false }) : shortDate(stamp.toLocaleDateString("zh-CN"))
}

function timeCell(at) {
  return `<td title="${at ? textDate(at) : ""}">${reviewTime(at)}</td>`
}

function reviewRow({ post, row, receipt, label }) {
  const person = row === post ? "" : row.id
  const kind = receipt?.channel || "post"
  const at = receipt?.at || post.updated
  const action = receipt ? "撤销标记" : "放回待处理"
  return `<tr>${timeCell(at)}<td>${escape(row.nick ?? post.author)}</td>
    <td>${escape(label)}</td><td>${escape(receipt?.text ?? post.title)}</td>
    <td><button data-review="${escape(post.id)}" data-person="${escape(person)}" data-kind="${escape(kind)}">${action}</button></td></tr>`
}

function reviewView() {
  const sent = inbox.posts.flatMap(sentRows)
  const moved = inbox.posts.filter((post) => !isPending(post)).map((post) => ({ post, row: post, label: MARKS[post.state] }))
  const time = (item) => item.receipt?.at || item.post.updated || 0
  const rows = [...sent, ...moved].sort((a, b) => time(b) - time(a))
  const table = `<table><thead><tr><th>时间</th><th>对象</th><th>动作</th><th>内容</th><th>操作</th></tr></thead>
    <tbody>${rows.map(reviewRow).join("")}</tbody></table>`
  const none = '<div class="empty"><p>还没有操作记录。标记发送、稍后跟进或完成帖子后，可在这里查看。</p><button class="outline" data-view="inbox">返回线索</button></div>'
  return `<section class="review">${reviewCards(sent)}<div class="history"><h3>操作记录</h3>${rows.length ? table : none}</div></section>`
}

function undoReceipt(row, key) {
  const receipt = row[key]
  if (!receipt) return
  row.drafts[receipt.channel] = receipt.text
  delete row[key]
  if (row.state === "sent") row.state = "todo"
  changed()
}

function restoreEntry(id, data) {
  const post = postById(id)
  const row = data.person ? post.comments.find((item) => item.id === data.person) : post
  if (data.kind !== "post") {
    undoReceipt(row, data.kind === "dm" ? "dmSent" : "sent")
    return notify("已撤销本地标记，帖子状态和原平台消息保持不变")
  }
  if (!isPending(post)) setState(post, "todo")
  resetFilter()
  ui.layout = matchMedia("(max-width: 720px)").matches ? "focus" : "list"
  selectPost(post)
  notify("已放回待处理")
}
