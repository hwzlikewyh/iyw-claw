const GOAL_LIMIT = 300
const AI_COUNT = 3
const aiGuide = (row, channel = "reply") => row.analysis?.[channel]
const leadTag = (row) => row.guide?.tag || aiGuide(row)?.tag
const matchLevel = (post) => post.guide?.match || aiGuide(post)?.match || aiGuide(post, "dm")?.match

function aiMaterial() {
  const post = current(), row = draftOwner()
  return { post: post.title, channel: ui.channel, comment: row === post ? "" : row.text }
}

function analysisPrompt(input) {
  const target = input.channel === "dm" ? "私信原帖作者" : input.comment ? "回复这条评论" : "评论原帖"
  const comment = input.comment ? `<p><b>评论</b>${escape(input.comment)}</p>` : ""
  return `<p>${target}</p><div class="material"><p><b>原帖</b>${escape(input.post)}</p>${comment}</div>
    <label class="goal">本次模型或路由组 ${modelSelect("single-model", "")}</label>
    <div id="single-route">${channelField("single", "", "")}</div>
    <label class="goal">业务说明 <span class="meta">选填，仅本次使用</span>
    <textarea id="goal" rows="3" maxlength="${GOAL_LIMIT}" placeholder="例如介绍我们的服务，先了解对方的出口目的地"></textarea></label>
    ${referencePanel()}
    <p class="meta">仅向模型提交以上资料和回复方式。生成三条候选供你选择，保留当前草稿。可能消耗模型额度。</p>`
}

async function analyzeLead() {
  const input = aiMaterial()
  const postId = ui.post, rowId = draftOwner().id
  const verify = () => {
    if (postId !== ui.post || rowId !== draftOwner()?.id || input.channel !== ui.channel) throw Error("当前线索已切换，请重新选择拟回复的对象")
  }
  if (!previewMode) await readPage(() => fetchModels(true), "正在同步模型…")
  verify()
  const hint = previewMode ? '<p class="meta">本机预览未连接模型，打开已授权的插件后可生成建议。</p>' : ""
  if (!await ask("AI 拟回复", analysisPrompt(input) + hint, previewMode ? "知道了" : "生成建议")) return
  const goal = $("#goal").value.trim()
  const reference = $("#single-reference").value.trim()
  if (previewMode) return
  const route = requestedRoute($("#single-model").value, $("#single-channel")?.value)
  await readPage(async () => {
    verify()
    const guide = guideFor(await tool("iyw_social_suggest", { ...input, goal, ...route, reference }))
    if (guide?.sugs.length !== AI_COUNT) throw Error("建议不完整，请检查模型。已保留原稿。")
    verify()
    const row = draftOwner()
    const analysis = { ...row.analysis, [ui.channel]: guide }
    const next = { ...row, analysis }
    const post = current()
    const updated = row === post ? next : { ...post, comments: post.comments.map((item) => item === row ? next : item) }
    commitPage({ posts: inbox.posts.map((item) => item === post ? updated : item) })
    notify("建议已生成，选择一条放入草稿")
  }, "正在分析并拟回复…")
}

function analysisView() {
  const row = draftOwner()
  const guide = aiGuide(row, ui.channel)
  if (!guide || row[receiptKey()]) return ""
  const lines = guide.sugs.map((option, index) => {
    const selected = draftText() === suggestionText(row, option)
    return `<button class="candidate" data-candidate="${index}" ${picked(selected)}>
      <b>${escape(option[0])}</b><span class="grow">${escape(option[1])}</span>
      <span class="use">${selected ? "已采用" : "采用"}</span></button>`
  }).join("")
  const tag = row === current() ? MATCH_LABELS[guide.match] : guide.tag
  return `<details open class="assessment"><summary>AI 建议　${tag ? badge(tag) : ""} ${escape(guide.note)}</summary>${lines}</details>`
}

function restoreAnalysis(data) {
  const reply = guideFor(data?.reply), dm = guideFor(data?.dm)
  return reply || dm ? { reply, dm } : undefined
}

function availableAdvice() {
  return [...advice(), ...(aiGuide(draftOwner(), ui.channel)?.sugs || [])]
}

function refreshSelection() {
  const row = draftOwner()
  const text = draftText()
  for (const button of document.querySelectorAll("[data-candidate], [data-suggestion]")) {
    const { candidate, suggestion } = button.dataset
    const ai = candidate != null
    const option = ai ? aiGuide(row, ui.channel).sugs[candidate] : advice()[suggestion]
    const selected = text === suggestionText(row, option)
    button.setAttribute("aria-pressed", String(selected))
    if (ai) button.querySelector(".use").textContent = selected ? "已采用" : "采用"
  }
}
