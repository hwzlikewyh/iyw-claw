// 历史任务没有逐页记录。仅当最近一次运行与现有数据能唯一对应时，才提示补取未查过的帖子。
function legacyGap(task, run) {
  if (run.stats || run.status !== "failed" || task.runs.length !== 1 || task.updated !== run.at) return []
  if (!task.recipe?.comments || run.action !== task.recipe.action || run.platform !== task.recipe.platform) return []
  const added = Number(/新增 (\d+) 帖/u.exec(run.summary)?.[1])
  const rows = inbox.posts.filter((row) => row.tasks.includes(task.id))
  if (!added || added !== rows.length || !rows.every((row) => row.platform === run.platform)) return []
  const unknown = rows.filter((row) => !row.queried)
  const known = rows.filter((row) => row.queried >= run.started && row.queried <= run.at)
  if (unknown.length !== 1 || unknown[0].comments.length || known.length !== added - 1) return []
  return [{ action:"comments", label:"未保存主评论页", post:unknown[0].id, message:"这条帖子的评论查询结果不明，请先核对调用记录" }]
}

function runIssues(task, run) {
  if (Array.isArray(run.issues)) return run.issues
  if (!run.recovered?.length) return legacyGap(task, run)
  return run.recovered.map((item) => ({ action:"comments", label:"主评论", post:item.post }))
}

function recoveryResult(run, issue) {
  if (!["comments", "replies"].includes(issue.action)) return
  return run.recovered?.find((item) => item.post === issue.post && item.parent === issue.parent)
}

function recoveryTarget(task, run, issue) {
  if (!issue?.post || !task?.recipe || task.running || task.runs?.[0] !== run) return
  if (recoveryResult(run, issue) || !["partial", "failed"].includes(run.status)) return
  const post = inbox.posts.find((row) => row.id === issue.post && row.tasks.includes(task.id))
  if (!post || post.platform !== run.platform || post.comments.length >= MAX_COMMENTS) return
  if (post.queried > run.at || !run.started || run.started > run.at) return
  if (issue.action === "comments" && !issue.parent) {
    if (issue.more) return post.queried >= run.started && post.next && issue.seen < run.stats?.limit ? post : undefined
    if (!post.queried || post.queried < run.started) return post
  }
  if (issue.action === "replies" && issue.parent && !issue.more && run.stats?.sub) {
    if (post.comments.some((row) => row.id === issue.parent && !row.parent)) return post
  }
}

function recoveryQuery(post, issue) {
  const target = post.platform === "mp" ? post.url : post.sourceId
  return { platform:post.platform, action:issue.action, target, parent:issue.parent, next:issue.more ? post.next : null }
}

function mergeRecovered(post, page, { run, issue, recipe }) {
  const updated = { ...post, comments:[...post.comments] }
  const { parent } = issue
  const limit = (run.stats?.limit ?? recipe.comments) - (issue.seen || 0)
  const sub = run.stats?.sub ?? recipe.sub
  const rows = selectCommentRows(page.rows, { seen:new Set(), parent, existing:post.comments }, { limit, sub })
  const added = addComments(updated, rows)
  if (!parent) {
    updated.next = page.next
    updated.queried = Date.now()
    updated.total = Math.max(page.total, post.total, updated.comments.length)
  }
  const receipt = { post:post.id, parent, added, at:Date.now(), more:!!page.next }
  return { updated, receipt }
}

function saveRecovery(task, post, { issue, page }) {
  const run = task.runs[0]
  const { updated, receipt } = mergeRecovered(post, page, { run, issue, recipe:task.recipe })
  const log = { ...run, recovered:[...(run.recovered || []), receipt] }
  const saved = { ...task, runs:[log, ...task.runs.slice(1)] }
  delete saved.recovery
  commitPage({
    posts:inbox.posts.map((row) => row === post ? updated : row),
    tasks:inbox.tasks.map((row) => row === task ? saved : row),
  })
  return receipt.added
}

// 先以读取到的版本占用整个任务。这里不能在版本冲突时合并重试，避免两个窗口都发出查询。
async function reserveRecovery(task) {
  const state = structuredClone(inbox)
  const grace = 30_000
  const recovery = { id:taskId(), until:Date.now() + READ_REQUEST_MS + grace }
  state.tasks.find((row) => row.id === task.id).recovery = recovery
  const { revision } = await tool("save_lead_inbox", state)
  if (revision !== state.revision + 1) throw Error("补采记录未能确认，未发出查询")
  state.revision = revision
  savedSnapshot = state
  inbox.revision = revision
  task.recovery = recovery
  return recovery.id
}

async function recoverOne(task, post, issue) {
  const ticket = await reserveRecovery(task)
  try {
    if (task !== currentTask() || !sameValue(inbox, savedSnapshot)) throw Error("任务已变化，未发出查询")
    const query = recoveryQuery(post, issue)
    const result = await tool("iyw_social_read", query)
    return saveRecovery(task, post, { issue, page:parsePage(result.data, query) })
  } finally {
    // 保存成功时 saveRecovery 已经随回执解除占用。取消或失败时只解开自己的占用。
    const active = taskById(task.id)
    if (active?.recovery?.id === ticket) {
      delete active.recovery
      changed()
      await flush()
    }
  }
}

async function recoverPage(index) {
  if (notReady() || previewMode) return
  const original = currentTask(), run = original?.runs?.[0]
  if (!run) return
  const expected = runIssues(original, run)[index]
  const previous = recoveryTarget(original, run, expected)
  if (!previous) throw Error("本页已更新，请查看最新记录")
  let added
  await readPage(async () => {
    updateState(await tool("read_lead_inbox"))
    await syncPlans()
    const task = currentTask(), latest = task?.runs?.[0]
    if (planError || !canEdit(task)) throw Error("请先同步并暂停定时任务，再补采单页")
    if (task?.id !== original.id || latest?.at !== run.at || latest?.ticket !== run.ticket) throw Error("运行记录已更新，请重新核对")
    const issue = runIssues(task, latest)[index]
    const post = recoveryTarget(task, latest, issue)
    if (!post || !sameValue(expected, issue) || previous.queried !== post.queried || !sameValue(previous.next, post.next)) throw Error("数据已变化，请重新核对缺页")
    added = await recoverOne(task, post, issue)
  }, "正在核对并补采单页…")
  if (added != null) notify("已补采 1 页，新增 " + added + " 条评论")
}
