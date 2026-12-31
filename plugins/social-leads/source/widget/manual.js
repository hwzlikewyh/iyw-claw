const MIN_CONTENT = 6
function manualPanel() {
  const platforms = Object.entries(PLATFORMS).map(([value, text]) => `<option value="${value}">${text}</option>`).join("")
  return `<div id="manual-import"><div class="row"><label class="job-field"><span>平台</span><select id="manual-source">${platforms}</select></label>
    <label class="job-field grow"><span>作者</span><input id="manual-author" maxlength="80" placeholder="昵称或账号名"></label></div>
    <label class="job-field"><span>原帖正文</span><textarea id="manual-body" rows="5" required minlength="${MIN_CONTENT}" maxlength="${MAX_TITLE}" placeholder="粘贴至少 6 个字的帖子内容"></textarea></label>
    <label class="job-field"><span>原帖链接 · 选填</span><input id="manual-url" type="url" maxlength="${URL_LIMIT}" placeholder="https://"></label>
    <p class="meta">仅保存到本地。导入后可以选择 AI 拟回复。</p></div>
    <div class="row file-picker"><div class="grow meta">已有 JSON 备份或原版素材</div><button id="pick-json" class="outline">${icon("upload")} 选择文件</button></div>`
}

function manualSource(platform, target, url) {
  if (!target) return ""
  return identifier(target) || (platform === "mp" && articleId({ url:url.href }, {}))
}

function manualPost() {
  const platform = $("#manual-source").value
  const title = $("#manual-body").value.trim()
  const author = $("#manual-author").value.trim() || "未署名"
  if (title.length < MIN_CONTENT) throw Error("正文至少需要 6 个字")
  const address = $("#manual-url").value.trim()
  const url = address ? publicLink(address, platform) : null
  const target = url && postTarget(url, platform)
  const reference = manualSource(platform, target, url)
  const sourceId = reference || taskId()
  return { id:platform + ":" + sourceId, sourceId, platform, title, author, localOnly:!reference,
    url:url?.href || "", total:0, likes:0, comments:[], tasks:[], state:"todo", drafts:{} }
}

function addManual(post) {
  const existing = inbox.posts.find((row) => row.id === post.id || (post.url && row.url === post.url))
  if (existing) {
    if (!isPending(existing)) return notify("此帖已处理，可在复盘中放回队列")
    resetFilter()
    selectPost(existing)
    return notify("已定位到已有原帖")
  }
  const task = inbox.tasks.find((item) => item.manual && item.platform === post.platform) ||
    { ...importTask("手动导入 · " + PLATFORMS[post.platform]), platform:post.platform, manual:true }
  if (!taskById(task.id) && inbox.tasks.length >= MAX_TASKS) throw Error("请先整理历史任务")
  addPosts(task, [post], false)
  openTask(task)
  selectPost(postById(post.id), "")
  if (matchMedia("(max-width: 720px)").matches) ui.layout = "focus"
  notify("已导入，确认后可生成回复建议")
}

async function importLead() {
  const result = ask("导入线索", manualPanel(), "导入帖子")
  let post
  $("#pick-json").onclick = () => { $("#sheet").close(); $("#upload").click() }
  $("#confirm").onclick = () => {
    try { post = manualPost(); $("#sheet").close("yes") }
    catch (error) {
      const field = $("#manual-body").value.trim().length < MIN_CONTENT ? $("#manual-body") : $("#manual-url")
      field.setCustomValidity(error.message)
      field.reportValidity()
      field.setCustomValidity("")
    }
  }
  if (!await result || !post) return
  addManual(post)
  draw()
  await flush()
}
