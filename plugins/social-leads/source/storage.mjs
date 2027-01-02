import { mkdir, open, readFile, rename, unlink } from "node:fs/promises"
import { join } from "node:path"

const MAX_BYTES = 6 * 1024 * 1024
const MAX_POSTS = 1500
const MAX_TASKS = 200
const MAX_COMMENTS = 1200
const STALE_AFTER = 60_000
const empty = () => ({ revision: 0, tasks: [], posts: [] })

async function statePath() {
  const root = process.env.IYW_PLUGIN_DATA_DIR
  if (!root) throw Error("请在原助理的已授权账号内打开社媒线索")
  const directory = join(root, "inbox")
  await mkdir(directory, { recursive: true, mode: 0o700 })
  return join(directory, "leads.json")
}

const platforms = new Set(["douyin", "xiaohongshu", "wechat", "mp"])
const states = new Set(["todo", "later", "skip", "done", "sent"])
const isText = (v) => typeof v === "string"
const validId = (id) => isText(id) && /^[a-zA-Z0-9_-]{1,100}$/.test(id)
const validCount = (n) => Number.isSafeInteger(n) && n >= 0

function validTask(task) {
  return validId(task?.id) && platforms.has(task.platform) && isText(task.keyword) &&
    isText(task.source) && validCount(task.updated)
}

function validReceipt(receipt) {
  return !receipt || (validCount(receipt.at) && isText(receipt.text))
}

function validDrafts(drafts) {
  return !!drafts && typeof drafts === "object" && !Array.isArray(drafts) && Object.values(drafts).every(isText)
}

function validRow(row) {
  if (!states.has(row?.state) || !validCount(row.likes)) return false
  if (!validDrafts(row.drafts) || ![row.sent, row.dmSent].every(validReceipt)) return false
  if (!row.guide) return true
  return Array.isArray(row.guide.sugs) && row.guide.sugs.every((item) => Array.isArray(item) && item.every(isText))
}

function validComment(row) {
  return validRow(row) && validId(row.id) && isText(row.nick) && isText(row.text)
}

function matchesTask(post, tasks) {
  if (!platforms.has(post.platform) || !validId(post.sourceId) || post.id !== post.platform + ":" + post.sourceId) return false
  return Array.isArray(post.tasks) && post.tasks.length && post.tasks.every((id) => tasks.has(id))
}

function validPost(post, tasks) {
  if (!validRow(post) || !matchesTask(post, tasks)) return false
  if (!isText(post.title) || !isText(post.author) || !validCount(post.total)) return false
  return Array.isArray(post.comments) && post.comments.length <= MAX_COMMENTS && post.comments.every(validComment)
}

function validateSettings(settings) {
  if (settings == null) return
  const model = settings.model ?? ""
  if (!isText(model) || model.length > 256 || /[\p{Cc}\p{Cf}]/u.test(model)) throw Error("模型设置无效")
  const channel = settings.modelChannel ?? ""
  if (!isText(channel) || (channel && (!model || model.startsWith("route-group:") || !/^[1-9]\d{0,18}$/u.test(channel)))) throw Error("模型渠道设置无效")
  if (settings.library && !Array.isArray(settings.library)) throw Error("参考资料格式无效")
}

function validate(data) {
  if (!data) throw Error("线索文件为空")
  validateSettings(data.settings)
  if (!validCount(data.revision)) throw Error("线索版本无效")
  if (![data.tasks, data.posts].every(Array.isArray)) throw Error("线索数据结构无效")
  if (data.tasks.length > MAX_TASKS || data.posts.length > MAX_POSTS) throw Error("工作台容量已满，请先导出并整理历史任务")
  if (!data.tasks.every(validTask)) throw Error("线索任务格式无效")
  const tasks = new Set(data.tasks.map((task) => task.id))
  if (tasks.size !== data.tasks.length) throw Error("线索任务标识重复")
  if (!data.posts.every((post) => validPost(post, tasks))) throw Error("帖子格式无效或单帖评论超过 1200 条")
  return data
}

async function read(path) {
  try {
    const raw = await readFile(path, "utf8")
    if (Buffer.byteLength(raw) > MAX_BYTES) throw Error("线索文件超过限制")
    return validate(JSON.parse(raw))
  } catch (error) {
    if (error.code === "ENOENT") return empty()
    throw Error("无法读取线索文件，已保留原文件，请检查账号存储")
  }
}

export async function load() {
  return read(await statePath())
}

// 多进程共用账号私有目录。独占临时文件并复核版本，提交后原子替换。
async function lock(path) {
  try {
    return await open(path, "wx", 0o600)
  } catch (error) {
    if (error.code !== "EEXIST") throw error
    const { stat } = await import("node:fs/promises")
    const info = await stat(path)
    if (Date.now() - info.mtimeMs <= STALE_AFTER) throw Error("另一窗口正在保存，请稍后重试")
    await rename(path, path + ".interrupted-" + Date.now())
    return open(path, "wx", 0o600)
  }
}

export async function save(input) {
  const path = await statePath()
  const { revision, tasks, posts, settings } = validate(input)
  const data = JSON.stringify({ revision: revision + 1, tasks, posts, settings })
  if (Buffer.byteLength(data) > MAX_BYTES) throw Error("已达到 6 MB，请导出后整理历史任务")
  const temp = path + ".writing"
  const file = await lock(temp)
  let committed = false
  try {
    if ((await read(path)).revision !== revision) throw Error("另一窗口已更新线索，请导出未保存内容后重新载入")
    await file.writeFile(data, "utf8")
    await file.sync()
    await file.close()
    await rename(temp, path)
    committed = true
    return { revision: revision + 1 }
  } finally {
    await file.close()
    if (!committed) await unlink(temp).catch(() => {})
  }
}
