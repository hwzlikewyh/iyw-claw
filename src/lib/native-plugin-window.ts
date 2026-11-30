import { isDesktop } from "./transport"
import { retainDraftPluginContext } from "./plugin-draft-context"
import type { PluginPanelChoice } from "./plugin-panel"

const OPEN_TIMEOUT_MS = 90_000
type Host = Window & { ipc?: { postMessage: (value: string) => void } }

export function nativePluginWindowView() {
  if (typeof window === "undefined" || !(window as Host).ipc) return null
  const query = new URLSearchParams(location.search)
  return query.get("pluginWindows") === "1" ? query.get("view") : null
}

export function canDetachPluginWindow() {
  return isDesktop() || nativePluginWindowView() !== null
}

export function postNativePluginWindow(action: string, data = {}) {
  const view = nativePluginWindowView()
  if (!view) throw Error("请重新打开新版工作台")
  ;(window as Host).ipc!.postMessage(JSON.stringify({ view, action, ...data }))
}

export function openNativePluginWindow(
  app: PluginPanelChoice,
  conversationId: number | null
) {
  const request = crypto.randomUUID()
  const event = `gpui-plugin-window-${request}`
  const release = retainDraftPluginContext(conversationId ?? 0)
  return new Promise<string>((resolve, reject) => {
    let opened = false
    const cleanup = () => {
      clearTimeout(timer)
      window.removeEventListener(event, receive)
      release()
    }
    const receive = (reply: Event) => {
      const value = (reply as CustomEvent).detail
      if (value?.closed || value?.error) {
        cleanup()
        if (!opened) reject(Error(value.error || "插件窗口已关闭"))
      } else if (value?.ready) {
        opened = true
        clearTimeout(timer)
        resolve(request)
      }
    }
    const timer = setTimeout(() => {
      cleanup()
      postNativePluginWindow("cancelPluginWindow", { request })
      reject(Error("打开插件窗口超时，原页面已保留"))
    }, OPEN_TIMEOUT_MS)
    window.addEventListener(event, receive)
    try {
      postNativePluginWindow("openPluginWindow", {
        request,
        conversation: conversationId,
        slug: app.pluginSlug,
        appKey: app.appKey,
        version: app.version,
        label: app.label,
      })
    } catch (error) {
      cleanup()
      reject(error)
    }
  })
}
