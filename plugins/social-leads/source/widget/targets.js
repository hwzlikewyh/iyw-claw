const TERM_LIMIT = 10
const URL_LIMIT = 2048
const ALLOWED_HOSTS = {
  douyin: ["www.douyin.com", "douyin.com", "v.douyin.com", "www.iesdouyin.com"],
  xiaohongshu: ["www.xiaohongshu.com", "xiaohongshu.com", "xhslink.com", "www.xhslink.com"],
  wechat: ["weixin.qq.com", "channels.weixin.qq.com", "channel.weixin.qq.com"],
  mp: ["mp.weixin.qq.com"],
}
const topicId = (text) => /^[A-Za-z0-9_@.-]{1,100}$/u.test(text) ? text : ""
const originalLink = (value) => value.startsWith("https://")

function siteMatches(url, platform) {
  return ALLOWED_HOSTS[platform]?.includes(url.hostname) && url.protocol === "https:" && !url.port && !url.username && !url.password
}

function publicLink(value, platform) {
  let url
  try { url = new URL(value) } catch { throw Error("请输入完整的 HTTPS 链接") }
  if (!siteMatches(url, platform) || value.length > URL_LIMIT) throw Error("链接与所选平台不符，请粘贴公开主页或原帖链接")
  url.hash = ""
  const allowed = ["__biz", "mid", "idx", "sn", "scene", "object_id", "export_id", "username", "id", "user_id", "aweme_id"]
  for (const name of [...url.searchParams.keys()]) if (!allowed.includes(name)) url.searchParams.delete(name)
  return url
}

function fromProfile(url, platform) {
  const path = url.pathname
  const match = platform === "douyin" ? path.match(/^\/user\/([\w-]+)/u) : path.match(/^\/user\/profile\/([\w-]+)/u)
  const id = match?.[1] || url.searchParams.get("username") || url.searchParams.get("user_id")
  if (!id || !topicId(id)) throw Error("未识别到账号标识，请改用完整账号主页、昵称或 @账号标识")
  return id
}

function postTarget(url, platform) {
  if (platform === "mp" && !/^\/s(?:\/|$)/u.test(url.pathname)) throw Error("请输入公众号文章链接")
  if (url.pathname === "/") throw Error("请输入具体帖子的分享链接")
  const douyin = url.pathname.match(/^\/(?:video|note)\/(\d+)/u)
  const note = url.pathname.match(/^\/(?:explore|discovery\/item)\/([\w-]+)/u)
  if (platform === "douyin" && douyin) return douyin[1]
  if (platform === "xiaohongshu" && note) return note[1]
  return url.href
}

function queryFor(recipe, text) {
  const { action, platform } = recipe
  const query = { platform, action, target: text.trim() }
  if (!query.target || /[\p{Cc}\p{Cf}]/u.test(text)) throw Error("采集对象为空或含不可见字符")
  if (["search", "index"].includes(action)) return query
  if (action === "post") {
    if (!originalLink(text)) throw Error("指定帖子需要完整的 HTTPS 分享链接")
    return { ...query, target: postTarget(publicLink(text, platform), platform) }
  }
  return accountQuery(query, text)
}

function accountQuery(query, text) {
  const { platform } = query
  if (originalLink(text)) return { ...query, target: fromProfile(publicLink(text, platform), platform) }
  if (text.startsWith("@") && topicId(text.slice(1))) return { ...query, target: text.slice(1) }
  if (["wechat", "mp"].includes(platform) && /^(?:gh_|wxid_)|@finder$/u.test(text)) return query
  return { ...query, action: "resolve" }
}

// 只在昵称唯一且完全一致时接着读取作品。避免把第一个搜索结果当作目标账号。
function accountResult(payload, query) {
  const matches = new Set()
  const queue = [payload]
  const visited = new Set()
  const MAX_NODES = 6000
  while (queue.length && visited.size < MAX_NODES) {
    const row = queue.pop()
    if (!row || typeof row !== "object" || visited.has(row)) continue
    visited.add(row)
    const id = accountKey(row, query.platform)
    if (id && matchesName(row, query.target)) matches.add(id)
    queue.push(...Object.values(row).filter((child) => child && typeof child === "object").slice(0, MAX_NODES))
  }
  if (matches.size !== 1) throw Error("未找到唯一同名账号，请改用主页链接或 @账号标识")
  return { platform: query.platform, action: "account", target: [...matches][0] }
}

function matchesName(row, target) {
  const name = row.nickname ?? row.nickName ?? row.nick_name ?? row.name
  return typeof name === "string" && name.trim() === target
}

function accountKey(row, platform) {
  if (platform === "douyin") return topicId(row.sec_uid || row.sec_user_id || "")
  if (platform === "xiaohongshu") return topicId(row.user_id || row.userid || row.userId || "")
  return wechatId(row, platform)
}

function wechatId(row, platform) {
  const id = topicId(row.username || row.userName || "")
  if (platform === "wechat") return /@finder$/u.test(id) ? id : ""
  return /^gh_/u.test(id) ? id : ""
}

if (typeof module !== "undefined") module.exports = { queryFor, accountResult, publicLink }
