import { useTabStore } from "@/stores/tab-store"
import { bindDraftPluginContext } from "./plugin-draft-context"
import { isAgentType } from "./types"

type Binding = {
  view: string
  folder: number
  conversation: number
  directory: string
  agent: string
  title?: string
}
type Host = Window & {
  ipc?: { postMessage: (message: string) => void }
  __IYW_BOUND_DRAFT__?: Binding
}

export function nativeDraftDirectory(): Promise<string> | undefined {
  if (typeof window === "undefined") return
  const host = window as Host
  const query = new URLSearchParams(location.search)
  const view = query.get("view")
  if (!view || query.get("nativeDraft") !== "1" || !host.ipc) return
  const request = crypto.randomUUID()
  const event = `gpui-draft-directory-${request}`
  return new Promise((resolve, reject) => {
    const clean = () => {
      window.removeEventListener(event, receive)
      clearTimeout(timer)
    }
    const receive = (message: Event) => {
      const { path, error } = (message as CustomEvent).detail
      clean()
      if (typeof path === "string" && path) resolve(path)
      else reject(Error(error || "无法准备插件工作区"))
    }
    const timer = setTimeout(() => { clean(); reject(Error("准备插件工作区超时")) }, 30_000)
    window.addEventListener(event, receive)
    try {
      host.ipc!.postMessage(JSON.stringify({ view, request, action: "draftDirectory" }))
    } catch (error) {
      clean()
      reject(error)
    }
  })
}

export function observeNativeDraft(tabId: string, view: string, fail: (error: unknown) => void) {
  const host = window as Host
  let running = false
  const bind = async () => {
    const data = host.__IYW_BOUND_DRAFT__
    const tabs = useTabStore.getState()
    const tab = tabs.tabs.find((t) => t.id === tabId)
    if (running || !data || data.view !== view || tabs.activeTabId !== tabId || !tab) return
    if (!(data.conversation > 0 && data.folder > 0 && isAgentType(data.agent))) return
    if (tab.agentType !== data.agent || (tab.workingDir && tab.workingDir !== data.directory)
      || (tab.conversationId != null && tab.conversationId !== data.conversation)) return
    running = true
    try {
      if (tab.conversationId == null)
        tabs.bindConversationTab(tabId, data.conversation, data.agent, data.title || "", undefined, data.folder, data.directory)
      await bindDraftPluginContext(tabId)
    } catch (cause) {
      fail(cause)
    } finally {
      running = false
    }
  }
  const receive = () => { void bind() }
  window.addEventListener("gpui-bind-draft", receive)
  receive()
  return () => window.removeEventListener("gpui-bind-draft", receive)
}
