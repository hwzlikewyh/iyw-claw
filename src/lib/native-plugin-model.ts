import { useTabStore } from "@/stores/tab-store"
import { getAgentDisplayName } from "./agent-sdk-presentation"
import { draftPluginTab } from "./plugin-draft-context"
import type { PluginWindowContext } from "./plugin-window-context"
import { getTransport } from "./transport"
import { isAgentType } from "./types"

const READ_TIMEOUT_MS = 3_000
type Scope = {
  view: string
  tab: string
  conversation: number
  detached?: boolean
}
let active: Scope | null = null

export function registerNativePluginModel(scope: Scope) {
  active = scope
  return () => {
    if (active === scope) active = null
  }
}

function matches(scope: Scope, id: number) {
  if (scope.detached) return active === scope && scope.conversation === id
  const tabs = useTabStore.getState()
  if (active !== scope || tabs.activeTabId !== scope.tab) return false
  if (id < 0) return !scope.conversation && draftPluginTab(id) === scope.tab
  return (
    id > 0 &&
    scope.conversation === id &&
    tabs.rawTabs.some(
      (tab) => tab.id === scope.tab && tab.conversationId === id
    )
  )
}

function windowSnapshot(
  scope: Scope,
  id: number,
  reply: Event
): PluginWindowContext {
  const data = (reply as CustomEvent).detail
  if (typeof data?.error === "string") throw Error(data.error)
  if (
    !matches(scope, id) ||
    !isAgentType(data?.agent) ||
    typeof data.modelId !== "string" ||
    typeof data.modelName !== "string"
  )
    throw Error("当前原助理窗口已切换，请重新打开插件")
  return {
    windowId: scope.view,
    tabId: scope.tab,
    conversationId: id,
    agentLabel: getAgentDisplayName(data.agent),
    modelId: data.modelId,
    modelName: data.modelName,
  }
}

export function readNativePluginModel(
  id: number
): Promise<PluginWindowContext> | null {
  const scope = active
  if (!scope) return null
  const transport = getTransport()
  const ipc = (
    window as Window & { ipc?: { postMessage: (body: string) => void } }
  ).ipc
  if (!ipc || !matches(scope, id)) throw Error("插件尚未绑定当前原助理窗口")
  const request = crypto.randomUUID()
  const event = `gpui-plugin-model-${request}`
  return new Promise((resolve, reject) => {
    const finish = () => {
      clearTimeout(timer)
      window.removeEventListener(event, receive)
    }
    const receive = (reply: Event) => {
      finish()
      try {
        if (transport !== getTransport())
          throw Error("原助理连接已切换，请重新打开插件")
        resolve(windowSnapshot(scope, id, reply))
      } catch (error) {
        reject(error)
      }
    }
    const timer = setTimeout(() => {
      finish()
      reject(Error("读取当前窗口模型超时，请重试"))
    }, READ_TIMEOUT_MS)
    window.addEventListener(event, receive)
    try {
      ipc.postMessage(
        JSON.stringify({
          view: scope.view,
          action: "readPluginModel",
          request,
          conversation: id,
        })
      )
    } catch (error) {
      finish()
      reject(error)
    }
  })
}
