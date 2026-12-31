import { isDesktop } from "@/lib/transport"

export const labels = {
  douyin: "抖音",
  xiaohongshu: "小红书",
  wechat: "微信视频号",
  mp: "微信公众号",
}
const operations = new Map([
  ["index", "指数选题"],
  ["search", "搜索帖子"],
  ["comments", "读取评论"],
  ["replies", "读取楼中楼"],
])
let confirming = false

export async function confirmSocialAction(message: string) {
  if (confirming) return false
  confirming = true
  try {
    if (!isDesktop()) return window.confirm(message)
    const { confirm } = await import("@tauri-apps/plugin-dialog")
    return await confirm(message, { title: "社媒线索", kind: "info" })
  } finally {
    confirming = false
  }
}

/** 查询有可能计费，确认由宿主显示，页面本身无法替用户通过。 */
export async function confirmSocialRead(params: unknown) {
  const request = (params as { arguments?: Record<string, unknown> })?.arguments
  if (!request || confirming || typeof request.target !== "string") return false
  if (!Object.prototype.hasOwnProperty.call(labels, String(request.platform)))
    return false
  const platform = labels[request.platform as keyof typeof labels]
  const target = request.target.replace(/[\p{Cc}\p{Cf}]/gu, " ").slice(0, 100)
  const operation = operations.get(String(request.action))
  if (!operation) return false
  const message =
    platform +
    " · " +
    operation +
    "\n" +
    target +
    "\n\n本次读取一页数据，可能消耗当前账号额度。继续查询？"
  return confirmSocialAction(message)
}
