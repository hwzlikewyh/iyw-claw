function knownRuns(task) {
  const running = task?.running
  const records = [...(task?.runs || [])]
  if (running) records.unshift({ ...running, at:running.started, status:"running" })
  const plan = activePlan(task)
  if (plan?.last && !records.some((row) => new Date(plan.last).valueOf() <= row.at)) {
    records.unshift({ at:plan.last, mode:plan.mode, status:plan.status, summary:"详情见原助理定时任务" })
  }
  return records
}

function displayStatus(run) {
  if (!run) return ""
  const saved = /新增 [1-9]\d* 帖|、[1-9]\d* 条评论/u.test(run.summary || "")
  return run.status === "failed" && !run.stats && saved ? "partial" : run.status
}

function runOverview(run) {
  const stats = run.stats
  if (!stats) return escape(run.summary)
  const nested = stats.nested || 0
  const main = stats.comments - nested
  const counts = ["新增 " + stats.added + " 帖", stats.comments + " 条评论"]
  const details = ["已读取 " + (stats.read - stats.failed) + " 页"]
  if (stats.failed) details.push(stats.failed + " 页未完成")
  if (stats.interrupted) details.push("1 次查询中断")
  if (stats.filtered) details.push("筛掉 " + stats.filtered + " 帖")
  if (stats.sub) details.push(main + " 条主评论", nested + " 条楼中楼")
  if (stats.ai) details.push("AI 分析 " + stats.ai + " 次")
  if (stats.aiFailed) details.push(stats.aiFailed + " 次分析未完成")
  const cells = details.map((text) => `<span>${escape(text)}</span>`).join("")
  return `<strong>${escape(counts.join("，"))}</strong><span class="meta run-metrics">${cells}</span>`
}

function recoveryAction({ task, run, latest }, issue, index) {
  const done = recoveryResult(run, issue)
  if (done) {
    const info = nextStamp(done.at) + " 补采 1 页，新增 " + done.added + " 条" + (done.more ? " · 平台还有后续页" : "")
    return `<span class="recovered">${escape(info)}</span>`
  }
  if (!latest || !recoveryTarget(task, run, issue)) return ""
  if (previewMode) return '<span class="meta">连接原助理后可单页补采</span>'
  if (recovering(task)) return '<span class="meta">补采中</span>'
  if (!canEdit(task) || planError) return '<span class="meta">同步并暂停定时任务后可补采</span>'
  return `<button class="outline" data-recover-page="${index}" aria-label="补采${escape(issue.label)}一页">补采这一页</button>`
}

function issueRow(ctx, issue, index) {
  const action = recoveryAction(ctx, issue, index)
  const post = inbox.posts.find((row) => row.id === issue.post && row.tasks.includes(ctx.task.id))
  const title = [issue.label, post?.title].filter(Boolean).join(" · ")
  return `<li><div class="grow"><b title="${escape(title)}">${escape(title)}</b>
    <span class="meta">${escape(issue.message || "")}</span></div>${action}</li>`
}

function issueList(ctx) {
  const { task, run, latest } = ctx
  const issues = runIssues(task, run)
  if (!issues.length) return ""
  const rows = issues.map((issue, i) => issueRow(ctx, issue, i)).join("")
  const note = rows.includes("data-recover-page") ? '<p class="meta">先核对调用记录。每次只补采所选页，确认后可能计费，不会重跑其他帖子。</p>' : ""
  const total = (run.stats?.failed || 0) + (run.stats?.aiFailed || 0)
  const count = (total > issues.length ? "前 " : "") + issues.length + " 项"
  const title = issues.every((issue) => recoveryResult(run, issue)) && total <= issues.length ? "补采记录" : "未完成明细"
  return `<details class="run-issues" ${latest ? "open" : ""}><summary>${title} · ${count}</summary>
    <ul>${rows}</ul>${note}</details>`
}

function runItem(task, entry, latest) {
  const status = displayStatus(entry)
  const label = runLabels[status] || "待核对"
  const note = (entry.warnings || []).join(" · ")
  const model = entry.model ? modelCaption(entry.model, "", entry.modelChannel) : ""
  const when = [nextStamp(entry.at), planLabels[entry.mode]].filter(Boolean).join(" · ")
  return `<article class="run-item"><div class="row wrap"><span class="run-status ${escape(status)}">${escape(label)}</span>
    <span class="meta grow">${escape(when)}</span>${model}</div>
    <div class="run-data">${runOverview(entry)}</div>${note ? `<div class="meta">${escape(note)}</div>` : ""}
    ${status === "running" ? "" : issueList({ task, run:entry, latest })}</article>`
}

function runLog(task) {
  const [last, ...history] = knownRuns(task)
  const count = task && taskCount(task.id)
  const go = count ? `<button data-task="${escape(task.id)}">查看 ${count} 条线索 ${icon("next")}</button>` : ""
  const previous = history.length ? `<details class="run-history"><summary>更早记录（${history.length}）</summary>
    ${history.map((row) => runItem(task, row, false)).join("")}</details>` : ""
  return `<section class="run-log"><div class="row"><h3 class="grow">运行记录</h3>${go}</div>
    ${last ? runItem(task, last, true) : '<p class="meta">还没有运行记录</p>'}${previous}</section>`
}
