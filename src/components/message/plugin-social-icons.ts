import type { SocialModel } from "./plugin-social-confirm"

export type ModelChannel = {
  id: string
  name: string
  status: "ok" | "warn"
  multiplier: number | null
  latencyMs: number | null
}
export type Choice = SocialModel & {
  value: string
  iconUrl?: string
  channels?: ModelChannel[]
}
const ICON_SIZE = 48
const ICON_LIMIT = 256 * 1024
const MAX_BRANDS = 32
const ICON_TIMEOUT = 8000
const icons = new Map<string, Promise<string | undefined>>()

// 目录图标由宿主读取并缩成静态 PNG。插件沙箱无需信任额外的脚本或网络来源。
async function thumbnail(url: string) {
  const response = await fetch(url, {
    signal: AbortSignal.timeout(ICON_TIMEOUT),
    credentials: "omit",
    referrerPolicy: "no-referrer",
    redirect: "error",
  })
  const length = Number(response.headers.get("content-length"))
  if (!response.ok || length <= 0 || length > ICON_LIMIT) return
  const blob = await response.blob()
  if (
    blob.size > ICON_LIMIT ||
    !["image/png", "image/webp", "image/jpeg"].includes(blob.type)
  )
    return
  const image = await createImageBitmap(blob)
  try {
    const canvas = document.createElement("canvas")
    canvas.width = canvas.height = ICON_SIZE
    const ctx = canvas.getContext("2d")
    if (!ctx) return
    ctx.drawImage(image, 0, 0, ICON_SIZE, ICON_SIZE)
    return canvas.toDataURL("image/png")
  } finally {
    image.close()
  }
}

function iconFor(url?: string) {
  if (
    !url ||
    url.includes("..") ||
    !/^https:\/\/vol-ai\.iywtu\.com\/model-icons\/[\w./-]+\.(png|webp|jpe?g)$/i.test(
      url
    )
  )
    return
  if (icons.has(url)) return icons.get(url)
  if (icons.size >= MAX_BRANDS) return
  const pending = thumbnail(url)
    .catch(() => undefined)
    .then((icon) => {
      if (!icon) icons.delete(url)
      return icon
    })
  icons.set(url, pending)
  return pending
}

export async function displayChoice({
  kind,
  value,
  name,
  iconUrl,
  channels,
}: Choice): Promise<Choice> {
  const clean = name.replace(/[\p{Cc}\p{Cf}]/gu, " ").trim()
  const fallback = kind === "group" ? "未命名路由组" : "未命名模型"
  return {
    value,
    kind,
    name: clean && clean !== value ? clean : fallback,
    icon: kind === "model" ? await iconFor(iconUrl) : undefined,
    channels: kind === "model" ? (channels ?? []) : undefined,
  }
}
