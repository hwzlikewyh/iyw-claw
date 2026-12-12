import { getTransport } from "@/lib/transport"
import type { ShareLocation, ShareRecord } from "./types"

export const DEFAULT_SHARE_PAGE = "https://ai.iyw.cn/#/share"
const DEFAULT_SHARE_API = "https://gateway.iyw.cn/iyw-fusion-api"

export function shareAction<T>(action: string, data: unknown): Promise<T> {
  return getTransport().call("conversation_share_action", { action, data })
}

export function validateShareBase(raw: string): string {
  const url = new URL(raw)
  const local = ["127.0.0.1", "localhost", "[::1]"].includes(url.hostname)
  if (
    (url.protocol !== "https:" && !(local && url.protocol === "http:")) ||
    url.username ||
    url.password ||
    url.search ||
    url.hash
  )
    throw new Error("分享服务地址无效")
  return url.toString().replace(/\/$/, "")
}

export function shareFileURL(
  location: ShareLocation,
  reference: string,
  download = false
) {
  const params = new URLSearchParams({ shareToken: location.token, reference })
  if (download) params.set("download", "1")
  return `${validateShareBase(location.apiBase)}/conversation-shares/file?${params}`
}

export function sharePageURL(location: ShareLocation, webBase: string) {
  const route = new URL(webBase)
  if (route.hash === "#/share" || route.hash === "#/share/") {
    route.hash = ""
    validateShareBase(route.href)
    route.hash =
      "/share?" +
      shareParameters(location, route.origin === "https://ai.iyw.cn")
    return route.href
  }
  const base = validateShareBase(webBase)
  // 旧安装的配置可能仍指向官方网关或前端兼容入口。
  if (
    [
      "https://ai.iyw.cn",
      "https://ai.iyw.cn/share.html",
      DEFAULT_SHARE_API + "/conversation-shares/view",
    ].includes(base)
  ) {
    return DEFAULT_SHARE_PAGE + "?" + shareParameters(location, true)
  }
  const root = `${base.replace(/\/+$/, "")}/`
  const url = new URL(base)
  if (
    !/\.html$/i.test(url.pathname) &&
    !/\/conversation-shares\/view\/?$/i.test(url.pathname)
  ) {
    return buildSharePageURL(location, new URL("share/", root))
  }
  return buildSharePageURL(location, url)
}

function shareParameters(location: ShareLocation, officialPage = false) {
  const params = new URLSearchParams({ token: location.token })
  if (!officialPage || location.apiBase !== DEFAULT_SHARE_API) {
    params.set("api", location.apiBase)
  }
  return params.toString()
}

function buildSharePageURL(location: ShareLocation, url: URL) {
  url.hash = shareParameters(location)
  return url.toString()
}

export function parseShareLocation(): ShareLocation {
  const params = new URLSearchParams(window.location.hash.slice(1))
  const token = params.get("token") ?? ""
  if (!/^[a-f0-9]{64}$/.test(token)) throw new Error("分享链接无效")
  return {
    token,
    apiBase: validateShareBase(params.get("api") ?? window.location.origin),
  }
}

export async function readShare(
  location: ShareLocation,
  signal?: AbortSignal
): Promise<ShareRecord> {
  const url = new URL(
    `${validateShareBase(location.apiBase)}/conversation-shares/read`
  )
  url.searchParams.set("shareToken", location.token)
  const controller = new AbortController()
  const abort = () => controller.abort()
  if (signal?.aborted) abort()
  signal?.addEventListener("abort", abort, { once: true })
  const timeout = setTimeout(abort, 15_000)
  try {
    const response = await fetch(url, {
      signal: controller.signal,
      cache: "no-store",
      referrerPolicy: "no-referrer",
    })
    if (!response.ok) throw new Error("分享暂时无法访问，请重试")
    const envelope = await response.json()
    if (envelope.code !== 1) throw new Error(envelope.message || "分享已失效")
    return envelope.data as ShareRecord
  } finally {
    clearTimeout(timeout)
    signal?.removeEventListener("abort", abort)
  }
}
