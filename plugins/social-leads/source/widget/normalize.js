const PLATFORMS = { douyin: "抖音", xiaohongshu: "小红书", wechat: "微信视频号", mp: "微信公众号" }
const SOURCES = { douyin: "抖音 · 视频搜索", index: "抖音 · 指数选题", xiaohongshu: "小红书 · 笔记", wechat: "微信视频号", mp: "微信公众号" }
const taskSource = (task) => task.action === "index" ? "index" : task.platform
function taskId() {
  if (crypto.randomUUID) return crypto.randomUUID()
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), n => n.toString(16).padStart(2, "0")).join("")
}
const IMAGE_HOSTS = new Set(["p3-byteindex-sign.byteimg.com", "p6-byteindex-sign.byteimg.com", "p9-byteindex-sign.byteimg.com",
  "p3.douyinpic.com", "p9.douyinpic.com", "p3-pc-sign.douyinpic.com", "p5-ex-gddgtc-sign.douyinpic.com",
  "p26-sign.douyinpic.com", "p11-sign.douyinpic.com", "sns-note-i2.xhscdn.com", "sns-webpic-qc.xhscdn.com", "sns-img-qc.xhscdn.com",
  "sns-i14-ae.rednotecdn.com", "mmbiz.qpic.cn"])
const MAX_FIELD = 4096
const MAX_TITLE = 800
const MAX_POSTS = 1500
const MAX_TASKS = 200
const MAX_COMMENTS = 1200
const MAX_FILE = 6 * 1024 * 1024
const MAX_WORDS = 100
const BODY_KEYS = ["data", "result", "response", "body", "payload", "search_result", "searchResult", "commentList", "searchResultList", "structuredContent", "finderResult", "app_msg_list", "article_list", "searchResultData", "data_list", "search_list", "user_posted_notes"]
const POST_KEYS = ["items", "data", "list", "aweme_list", "notes", "videos", "item_list", "feeds", "object", "objects", "itemList", "video_list", "videoList", "resultList", "finderObjects", "notes_list", "articles", "app_msg_list", "article_list", "appmsg_list", "objectList", "item_list_v2", "business_data"]
const COMMENT_KEYS = ["comments", "comment_list", "commentList", "comment", "list", "items", "elected_comment", "sub_comments", "reply_list", "replyList", "replies"]
const field = (value, max = MAX_FIELD) => ["string", "number"].includes(typeof value) ? String(value).trim().slice(0, max) : ""
function count(value) {
  const match = field(value, 32).replaceAll(",", "").match(/^(\d+(?:\.\d+)?)\s*([万亿wW])?\+?$/u)
  if (!match) return 0
  const units = { 万: 10_000, w: 10_000, W: 10_000, 亿: 100_000_000 }
  const number = Math.round(Number(match[1]) * (units[match[2]] ?? 1))
  return Number.isSafeInteger(number) ? number : 0
}
const array = (value) => Array.isArray(value) ? value : []

// 保留零值和布尔值，仅跳过平台未提供的字段。
function pickField(row, keys) {
  if (!row) return undefined
  const key = keys.find((name) => row[name] != null && row[name] !== "")
  return key ? row[key] : undefined
}

function media(source) {
  const url = field(source?.url_list?.[0] ?? pickField(source, ["url_default", "url"]) ?? source)
  try {
    const value = new URL(url)
    if (value.protocol === "https:" && IMAGE_HOSTS.has(value.hostname) && !value.port && !value.username && !value.password) return value.href
  } catch { return "" }
  return ""
}

function identifier(value) {
  if (typeof value === "number" && !Number.isSafeInteger(value)) return ""
  const id = field(value, MAX_WORDS + 1)
  if (id.length > MAX_WORDS) return ""
  return /^[\w-]+$/u.test(id) ? id : ""
}

function sourceUrl(platform, id, url) {
  const allowed = { douyin: "douyin.com", xiaohongshu: "xiaohongshu.com", wechat: "weixin.qq.com", mp: "mp.weixin.qq.com" }
  const host = allowed[platform]
  if (platform === "mp" && url) return articleUrl(url)
  if (typeof url === "string" && url.startsWith("https://")) {
    try {
      const link = new URL(url)
      if (validPostLink(link, host, platform)) return link.href
    } catch { /* 非法分享链接使用可验证的原帖地址。 */ }
  }
  if (platform === "douyin") return "https://www.douyin.com/video/" + id
  if (platform === "xiaohongshu") return "https://www.xiaohongshu.com/explore/" + id
  return ""
}

function articleUrl(value) {
  try {
    const link = new URL(value)
    if (link.hostname !== "mp.weixin.qq.com" || link.username || link.password || link.port) return ""
    if (!["http:", "https:"].includes(link.protocol) || !/^\/s(?:\/|$)/u.test(link.pathname)) return ""
    link.protocol = "https:"
    link.hash = ""
    for (const name of [...link.searchParams.keys()]) {
      if (!["__biz", "mid", "idx", "sn"].includes(name)) link.searchParams.delete(name)
    }
    return link.href
  } catch { return "" }
}

function validPostLink(link, host, platform) {
  if (link.username || link.password || link.port) return false
  if (platform === "xiaohongshu" && link.hostname === "xhslink.com") return true
  return link.hostname === host || link.hostname.endsWith("." + host)
}

function dateLabel(value) {
  const raw = field(value, 32)
  if (!/^\d{10}(\d{3})?$/.test(raw)) return raw.slice(0, 10)
  const time = Number(raw) * (raw.length === 10 ? 1000 : 1)
  return new Date(time).toLocaleDateString("zh-CN")
}

const creationDate = (row) => dateLabel(pickField(row, ["create_timestamp", "create_time", "createTime", "time", "publish_time", "publishTime", "update_time", "datetime", "timestamp"]))
const authorOf = (value) => field(pickField(value, ["nickname", "nickName", "nick_name", "name"]) ?? value, 80) || "未署名"
const likesOf = (row) => count(pickField(row, ["digg_count", "liked_count", "like_count", "likeCount", "likes", "like_num", "praise_num"]))

function postMedia(row, platform, id) {
  const cover = row.video?.cover ?? pickField(row, ["cover", "thumbnail", "cover_img_url", "cdn_url"]) ?? row.images_list?.[0] ?? row.objectDesc?.media?.[0]?.thumbUrl
  return { cover: media(cover), url: sourceUrl(platform, id, pickField(row, ["share_url", "url", "link", "content_url", "article_url"])) }
}

function articleId(row, item) {
  const url = postMedia(row, "mp", "").url
  if (!url) return ""
  const link = new URL(url)
  const short = link.pathname.match(/^\/s\/([\w-]+)/u)?.[1]
  if (short) return identifier(short)
  const main = link.searchParams.get("mid")
  const part = link.searchParams.get("idx") || "1"
  if (main) return identifier(main + "_" + part + "_" + (link.searchParams.get("__biz") || "").replace(/[^\w-]/gu, ""))
  return identifier(pickField(row, ["aid", "appmsgid", "id"]) || item.id)
}

function sourceIdentifier(row, item) {
  return identifier(pickField(row, ["aweme_id", "itemId", "note_id", "object_id", "objectId", "id"]) ?? item.id)
}

const isNonNote = (item) => item.model_type && item.model_type !== "note"

function postInfo(item, platform, local = false) {
  const row = pickField(item, ["aweme_info", "awemeInfo", "note_card", "note", "finderObject", "itemInfo", "aweme_detail", "article", "object_info"]) ?? item
  const id = platform === "mp" && !local ? articleId(row, item) : sourceIdentifier(row, item)
  if (!id || (platform === "xiaohongshu" && isNonNote(item))) return null
  const title = (platform === "mp" && row.title) || pickField(row, ["desc", "display_title", "title", "description", "content", "digest"]) || row.objectDesc?.description
  const user = pickField(row, ["author", "user", "contact", "nickname", "nickName", "nick_name"])
  const stats = pickField(row, ["statistics", "interact_info"]) ?? { ...row.objectDesc, ...row }
  return { id: platform + ":" + id, sourceId: id, platform, title: field(title, MAX_TITLE) || "无标题帖子", author: authorOf(user),
    ...postMedia(row, platform, id), date: creationDate(row), likes: likesOf(stats),
    total: count(pickField(stats, ["comment_count", "comments_count", "commentCount", "total", "comment_num", "comment_count_info"])), comments: [], tasks: [], state: "todo", drafts: {} }
}

function commentInfo(row) {
  const id = identifier(pickField(row, ["cid", "reply_id", "content_id", "comment_id", "commentId", "id"]))
  const text = field(pickField(row, ["text", "content", "comment_content", "commentContent"]))
  if (!id || !row) return null
  const author = pickField(row, ["user", "user_info", "nick", "nickname", "nick_name", "contact"])
  const replies = count(pickField(row, ["reply_comment_total", "sub_comment_count", "reply_count", "replyCount", "reply_num", "reply_total", "replies"]))
  return { id, text, replies, hot:row.hot === true || row.hot === 1, nick: authorOf(author), likes: likesOf(row), date: creationDate(row), state: "todo", drafts: {} }
}

function matchingComment(row, target) {
  const post = pickField(row, ["aweme_id", "note_id", "object_id", "objectId"])
  if (post != null && identifier(post) !== target) throw Error("评论与选中的原帖不匹配，未写入线索")
  return commentInfo(row)
}

function commentRows(rows, target) {
  const comments = []
  for (const row of rows.filter(Boolean)) {
    const root = matchingComment(row, target)
    if (!root) continue
    comments.push(root)
    const replies = array(pickField(row, ["sub", "sub_comments", "reply_comment", "reply_list", "replyList", "replies"]))
    for (const reply of replies.filter(Boolean)) {
      const child = matchingComment(reply, target)
      if (child) comments.push({ ...child, parent: root.id })
    }
  }
  return comments
}

function checkResponse(data) {
  const failure = [data.isError, data.error, data.http_error, data.unauthorized, data.rate_limited]
  if (data.success === false || failure.some(Boolean)) {
    throw Error("平台未完成本次查询，请检查授权与额度")
  }
  const searchOk = data.code === 1000 && data.success === true && data.ok === true && data.status === 200
  if (!searchOk && [data.code, data.status_code].some((v) => v != null && !["0", "200"].includes(String(v)))) {
    throw Error("平台未完成本次查询，请核对平台调用记录")
  }
}

function unwrap(raw, keys) {
  const queue = [raw]
  const layers = []
  const MAX_LAYERS = 16
  while (queue.length && layers.length < MAX_LAYERS) {
    const data = queue.shift()
    if (!data || typeof data !== "object") continue
    checkResponse(data)
    layers.unshift(data)
    if (Array.isArray(data)) return { items: data, info: {} }
    const items = keys.map((key) => data[key]).find(Array.isArray)
    if (items) return { items, info: Object.assign({}, ...layers.reverse()) }
    queue.push(...BODY_KEYS.map((key) => data[key]).filter(Boolean))
  }
  throw Error("无法识别该平台的数据结构，已保留原有线索")
}

function stopPaging(action, size, more) {
  return action === "index" || !size || [0, false, "0", "false"].includes(more)
}

function nextPage(info, size, query) {
  const config = info.business_config
  const more = config?.has_more ?? pickField(info, ["has_more", "hasMore", "has_next", "continueFlag", "continue_flag", "up_continue", "down_continue"])
  if (stopPaging(query.action, size, more) || [true, 1, "1"].includes(info.is_end)) return null
  const prev = query.next ?? {}
  const cursor = pickField(info, ["next_cursor", "cursor", "nextCursor"])
  if (query.action === "account") return accountPage(query.platform, { cursor, prev, info })
  if (["comments", "replies"].includes(query.action)) return threadPage(query, { cursor, prev, info })
  return searchPage(query.platform, { cursor, prev, info })
}

function changedToken(key, token, prev) {
  const value = field(token)
  return value && value !== "0" && value !== prev[key] ? { [key]: value } : null
}

function accountPage(platform, { cursor, prev, info }) {
  if (platform === "douyin") return changedToken("max_cursor", info.max_cursor, prev)
  if (platform === "wechat") return changedToken("last_buffer", info.last_buffer ?? info.lastBuffer, prev)
  if (platform === "xiaohongshu") return changedToken("cursor", cursor || info.notes?.at(-1)?.cursor, prev)
  if (platform === "mp") return changedToken("offset", info.next_offset ?? info.offset, prev)
  return changedToken("cursor", cursor, prev)
}

function threadPage(query, state) {
  const { prev, info } = state
  if (query.platform !== "mp") return commentPage(query, state)
  if (query.action === "comments") return changedToken("buffer", info.next_buffer ?? info.buffer, prev)
  const offset = count(info.next_offset)
  return offset > count(prev.offset) ? { offset } : null
}

function searchPage(platform, { cursor, prev, info }) {
  if (["wechat", "mp"].includes(platform)) return changedToken("cursor", cursor, prev)
  if (platform === "xiaohongshu") {
    const page = Math.max(1, count(prev.page)) + 1
    const search_id = field(prev.search_id || info.searchId || info.search_id)
    const search_session_id = field(prev.search_session_id || info.sessionId || info.search_session_id)
    return search_id && search_session_id ? { page, search_id, search_session_id } : null
  }
  const next = info.business_config?.next_page
  const offset = count(next?.cursor ?? cursor)
  if (offset <= count(prev.cursor)) return null
  const search_id = field(next?.search_id || info.log?.search_id || prev.search_id)
  return { cursor:offset, search_id, backtrace:field(info.business_config?.backtrace || prev.backtrace) }
}

function commentPage({ platform, action }, { cursor, prev, info }) {
  if (platform === "wechat") return changedToken("last_buffer", info.last_buffer ?? info.lastBuffer, prev)
  if (!cursor || String(cursor) === "0" || String(cursor) === String(prev.cursor)) return null
  if (platform === "douyin") return count(cursor) > count(prev.cursor) ? { cursor: count(cursor) } : null
  return { cursor: field(cursor), index: count(prev.index ?? (action === "replies" ? 1 : 0)) + 1 }
}

function singlePost(payload, query) {
  let row = payload
  const MAX_DEPTH = 10
  for (let i = 0; i < MAX_DEPTH && row; i++) {
    checkResponse(row)
    const item = Array.isArray(row) ? row[0] : row
    const article = typeof item?.content === "object" ? item.content : {}
    const extra = query.platform === "mp" ? { ...article, url:query.target } : {}
    const post = item && postInfo({ ...item, ...extra }, query.platform)
    if (post && post.title !== "无标题帖子") {
      if (!query.target.startsWith("https://") && post.sourceId !== query.target) break
      return { rows:[post], next:null, total:1 }
    }
    row = pickField(item, ["data", "result", "response", "object", "items", "notes", "note_list", "object_info", "article", "aweme_detail", "aweme_list", "appmsg"])
  }
  throw Error("未能识别指定帖子的正文或标识，请核对链接和平台")
}

function parsePage(payload, query) {
  const comments = ["comments", "replies"].includes(query.action)
  if (query.action === "post") return singlePost(payload, query)
  const { items, info } = unwrap(payload, comments ? COMMENT_KEYS : POST_KEYS)
  if (comments && info.object_id && identifier(info.object_id) !== query.target) throw Error("评论与选中的原帖不匹配，未写入线索")
  const posts = info.business_data === items ? items.map((card) => card?.data?.aweme_info) : items
  const rows = comments ? commentRows(items, query.target) : posts.filter(Boolean).map((item) => postInfo(item, query.platform)).filter(Boolean)
  if (items.length && !rows.length) throw Error("返回记录缺少有效标识或内容，未写入线索")
  return { rows, next: nextPage(info, items.length, query), total: count(info.total ?? info.total_count ?? info.comment_count) }
}

// 手动和定时采集共用合并规则，旧帖只追加任务关联，保留回复与处理进度。
function mergePage(state, task, { items, paginating = false }) {
  const previous = new Set(state.posts.map((row) => row.id))
  const batch = new Map(items.map((row) => [row.id, row]))
  const fresh = [...batch.values()].filter((post) => !previous.has(post.id))
  if (previous.size + fresh.length > MAX_POSTS) throw Error("工作台最多保留 1500 条帖子，请先导出并整理历史任务")
  if (paginating && !fresh.length) {
    const related = state.posts.some((post) => batch.has(post.id) && !post.tasks.includes(task.id))
    if (!related) task.next = null
  }
  const posts = [...fresh, ...state.posts].map((post) => {
    if (!batch.has(post.id) || post.tasks.includes(task.id)) return post
    return { ...post, tasks: [...post.tasks, task.id] }
  })
  const tasks = state.tasks.filter((item) => item.id !== task.id)
  return { data: { posts, tasks: [task, ...tasks] }, added: fresh.length }
}

if (typeof module !== "undefined") module.exports = { parsePage, mergePage, checkResponse, MAX_COMMENTS, IMAGE_HOSTS }
