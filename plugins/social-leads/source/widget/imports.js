function restoreReceipt(value, channel) {
  if (!value?.text || !Number.isSafeInteger(value.at) || value.at < 0) return undefined
  return { at: value.at, channel, text: field(value.text), original: value.original === true }
}

function restoreRow(row, data) {
  const state = Object.hasOwn(MARKS, data.state) ? data.state : "todo"
  const drafts = {}
  for (const channel of ["reply", "dm"]) {
    if (typeof data.drafts?.[channel] === "string") drafts[channel] = field(data.drafts[channel])
  }
  const sent = restoreReceipt(data.sent, "reply")
  const dmSent = row.platform ? restoreReceipt(data.dmSent, "dm") : undefined
  return { ...row, state, drafts, sent, dmSent, guide: guideFor(data.guide), analysis: restoreAnalysis(data.analysis),
    replyBase:field(data.replyBase), dmBase:field(data.dmBase),
    updated: Number(data.updated) || 0, previous: field(data.previous), previousDm: field(data.previousDm) }
}

function restorePost(raw) {
  if (!Object.hasOwn(PLATFORMS, raw?.platform)) throw Error("未识别的线索平台")
  const local = raw.localOnly === true
  const post = postInfo({ ...raw, id: raw.sourceId }, raw.platform, local)
  if (!post) throw Error("原帖标识无效")
  post.date = field(raw.date, 32)
  post.localOnly = local
  if (local) post.url = raw.url ? publicLink(raw.url, post.platform).href : ""
  post.comments = array(raw.comments).map((item) => {
    const comment = commentInfo(item)
    if (!comment) throw Error("评论记录无效")
    return restoreRow({ ...comment, date: field(item.date, 32), parent: identifier(item.parent) }, item)
  })
  if (post.comments.length > MAX_COMMENTS) throw Error("单帖评论超过上限")
  return restoreRow(post, raw)
}

function importTask(title) {
  return { id: taskId(), platform: "douyin", keyword: field(title, MAX_WORDS), source: "import", updated: Date.now() }
}

function readExport(data) {
  const groups = new Map(data.tasks.map((item) => [item.id, importTask(item.keyword || "导入的线索")]))
  const rows = data.posts.map((item) => {
    const post = restorePost(item)
    post.tasks = array(item.tasks).map((id) => groups.get(id)?.id).filter(Boolean)
    if (!post.tasks.length) throw Error("无法匹配导入记录的所属任务")
    return post
  })
  return { tasks: [...groups.values()], rows }
}

function importedVideos(videos, index) {
  if (videos) return videos
  return inbox.posts.filter((p) => p.platform === "douyin" && exactField(index, p.sourceId))
    .map((p) => ({ itemId: p.sourceId, title: p.title }))
}

function readOriginal(files) {
  const refs = originalRefs(files)
  if (!files["dy_videos.json"] && !files["dy_comments.json"] && refs.length) return { refs, rows:[], tasks:[] }
  return { ...importPostData(files), refs }
}

function importPostData(files) {
  const videos = files["dy_videos.json"]
  const index = files["dy_comments.json"] || {}
  if (videos && !Array.isArray(videos)) throw Error("视频文件格式无效")
  if (!videos && !Object.values(index).some((row) => Array.isArray(row?.comments))) {
    throw Error("选择原版 dy_videos.json 和 dy_comments.json，或本插件导出的 JSON 文件")
  }
  const task = importTask("导入 · " + new Date().toLocaleDateString("zh-CN"))
  const candidates = importedVideos(videos, index)
  const rows = candidates.map((item) => postInfo(item, "douyin")).filter(Boolean)
  if (!rows.length) throw Error("没有可匹配的抖音帖子，请先选择原版视频文件")
  let skipped = 0
  for (const post of rows) {
    const entry = exactField(index, post.sourceId)
    post.tasks = [task.id]
    post.total = count(entry?.total)
    addComments(post, commentRows(array(entry?.comments), post.sourceId))
    skipped += attachGuide(post, files)
  }
  return { tasks: [task], rows, skipped }
}

function mergeGuides(post, item) {
  post.guide ??= item.guide
  const original = new Map(post.comments.map((row) => [row.id, row]))
  for (const row of item.comments) {
    const match = original.get(row.id)
    if (match && row.guide && match.nick === row.nick && match.text === row.text) match.guide ??= row.guide
  }
}

function exportableInbox() {
  const { revision, tasks, posts } = inbox
  return { revision, tasks: tasks.map(({ id, keyword, platform, source, updated }) => ({ id, keyword, platform, source, updated })), posts }
}

function mergeImport({ tasks, rows, refs }) {
  const posts = structuredClone(inbox.posts)
  const byID = new Map(posts.map((post) => [post.id, post]))
  for (const item of rows) {
    const old = byID.get(item.id)
    if (!old) { byID.set(item.id, item); continue }
    mergeGuides(old, item)
    old.total = Math.max(old.total, item.total)
    addComments(old, item.comments)
    old.tasks = [...new Set([...old.tasks, ...item.tasks])]
  }
  const merged = { ...inbox, settings:mergeReferences(refs), posts: [...byID.values()], tasks: [...tasks, ...inbox.tasks], revision: inbox.revision }
  if (merged.posts.length > MAX_POSTS || merged.tasks.length > MAX_TASKS) throw Error("导入后将超过工作台容量，请先整理历史任务")
  if (new Blob([JSON.stringify(merged)]).size > MAX_FILE) throw Error("导入后将超过 6 MB，请分批整理后导入")
  return merged
}

async function readBundle(files) {
  if (files.length > originalFiles.length || files.some((file) => file.size > MAX_FILE)) {
    throw Error("最多同时选择七个原版 JSON 文件，每个不超过 6 MB")
  }
  const data = await Promise.all(files.map(async (file) => {
    try { return JSON.parse((await file.text()).replace(/^\uFEFF/, "")) }
    catch { throw Error("无法读取 JSON 文件「" + file.name + "」") }
  }))
  const first = data[0]
  if (files.length === 1 && Array.isArray(first?.tasks) && Array.isArray(first?.posts)) return readExport(first)
  const keys = files.map((file) => file.name.toLowerCase())
  if (new Set(keys).size !== keys.length || !keys.every((key) => originalFiles.includes(key))) {
    throw Error("请选择线索备份，或原版的 " + originalFiles.join("、"))
  }
  return readOriginal(Object.fromEntries(keys.map((key, i) => [key, data[i]])))
}

function describeBundle(bundle) {
  if (!bundle.refs?.length && (!bundle.tasks.length || !bundle.rows.length)) throw Error("文件内没有可导入的线索")
  const total = bundle.rows.reduce((sum, row) => sum + row.comments.length, 0)
  const skipped = bundle.skipped ? `<p>跳过 ${bundle.skipped} 个未唯一匹配的昵称标注或建议。</p>` : ""
  const refs = bundle.refs?.length ? `<p>将 ${bundle.refs.length} 条参考资料合并至本地，去重后保留。</p>` : ""
  const prompt = `<p>合并 ${bundle.rows.length} 条原帖、${total} 条评论和 ${bundle.tasks.length} 个任务。已有草稿和处理记录以当前工作台为准。</p>${refs}${skipped}`
  return prompt
}

async function importFiles(files) {
  if (!files.length || ui.reading || ui.loading) return
  const before = inbox
  const version = changes
  const check = () => {
    if (before !== inbox || version !== changes || ui.reading || ui.loading) throw Error("线索已变化，请重新选择导入文件")
  }
  const bundle = await readBundle(files)
  check()
  const prompt = describeBundle(bundle)
  const merged = mergeImport(bundle)
  if (!await ask("导入线索", prompt, "导入")) return
  if (writing) await writing
  check()
  merged.revision = inbox.revision
  inbox = merged
  if (bundle.tasks.length) openTask(bundle.tasks[0])
  changed()
  draw()
  await flush()
  notify("导入完成")
}
