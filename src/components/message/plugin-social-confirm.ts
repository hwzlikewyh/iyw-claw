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
export type SocialModel = {
  name: string
  kind: "model" | "group"
  icon?: string
  channelLabel?: string
}
export type SocialPrompt = {
  kind: "run" | "schedule" | "read" | "analyze" | "pause" | "remove"
  title: string
  subtitle: string
  targets?: string[]
  rows?: [string, string][]
  model?: SocialModel
  notice: string
  action: string
}
export type Confirmation = {
  prompt: SocialPrompt
  finish: (approved: boolean) => void
}
const displays = new WeakMap<
  HTMLIFrameElement,
  (request: Confirmation | null) => void
>()
const CONFIRM_MS = 180_000
let active: { frame: HTMLIFrameElement; cancel: () => void } | undefined

export function bindConfirmation(
  frame: HTMLIFrameElement,
  show: (request: Confirmation | null) => void
) {
  displays.set(frame, show)
  return () => {
    if (active?.frame === frame) active.cancel()
    displays.delete(frame)
  }
}

// 只有当前宿主对话框能完成确认。页面卸载、超时和重复请求均不授权。
export function confirmSocialAction(
  frame: HTMLIFrameElement,
  prompt: SocialPrompt
): Promise<boolean> {
  const show = displays.get(frame)
  if (!show || active || !frame.isConnected) return Promise.resolve(false)
  return new Promise((resolve) => {
    const cancel = () => finish(false)
    const timer = window.setTimeout(cancel, CONFIRM_MS)
    function finish(approved: boolean) {
      if (active?.cancel !== cancel) return
      active = undefined
      window.clearTimeout(timer)
      show?.(null)
      resolve(approved && frame.isConnected && displays.get(frame) === show)
    }
    active = { frame, cancel }
    show({ prompt, finish })
  })
}

export function shortTarget(value: string) {
  const text = value.replace(/[\p{Cc}\p{Cf}]/gu, " ")
  return text.startsWith("https://")
    ? text.split(/[?#]/)[0].slice(0, 100)
    : text.slice(0, 100)
}

/** 查询有可能计费，确认由宿主显示，页面本身无法替用户通过。 */
export async function confirmSocialRead(
  frame: HTMLIFrameElement,
  params: unknown
) {
  const request = (params as { arguments?: Record<string, unknown> })?.arguments
  if (!request || active || typeof request.target !== "string") return false
  if (!Object.prototype.hasOwnProperty.call(labels, String(request.platform)))
    return false
  const platform = labels[request.platform as keyof typeof labels]
  const target = shortTarget(request.target)
  const operation = operations.get(String(request.action))
  if (!operation) return false
  return confirmSocialAction(frame, {
    kind: "read",
    title: operation,
    subtitle: platform + (request.next ? " · 读取下一页" : " · 本次读取一页"),
    targets: [target],
    rows: [["账号用量", "查询 1 页"]],
    action: "继续查询",
    notice: "本次读取可能消耗账号额度。不会向平台发送消息。",
  })
}
