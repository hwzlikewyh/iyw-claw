import { getFolderConversation } from "@/lib/api"
import { getTransport } from "@/lib/transport"
import { extractAppCommandError } from "@/lib/app-error"
import { randomUUID } from "@/lib/utils"
import type { AgentType } from "@/lib/types"
import {
  openWorkbenchDraft,
  useTabStore,
  type TabItem,
} from "@/stores/tab-store"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import { readPreferences, updatePreferences, type Binding } from "./preferences"

type SessionTarget = {
  id: string
  label: string
  project?: { folderId: number }
  agent?: AgentType
}
const active = () => useTabStore.getState().activeTabId
const activeTab = () =>
  useTabStore.getState().rawTabs.find((tab) => tab.id === active())

function record(scope: string, id: string, tab: TabItem) {
  updatePreferences(scope, (value) => {
    value.bindings[id] = {
      tab: tab.id,
      conversation: tab.conversationId,
      folder: tab.folderId,
    }
  })
}

// 监听原有 bindConversationTab 的结果，首次发送或首次真实邀请前不建空对话。
export function watchBindings(scope: string) {
  if (!scope) return
  return useTabStore.subscribe((state, previous) => {
    if (state.rawTabs === previous.rawTabs) return
    const { bindings } = readPreferences(scope)
    const drafts = Object.entries(bindings).filter(
      ([, value]) => !value.conversation
    )
    for (const [id, binding] of drafts) {
      const tab = state.rawTabs.find(
        (item) => item.id === binding.tab && item.conversationId
      )
      if (tab?.isIndependentDraft) record(scope, id, tab)
    }
  })
}

function findOpen(binding?: Binding) {
  if (!binding) return
  return useTabStore
    .getState()
    .rawTabs.find((item) =>
      binding.conversation
        ? item.conversationId === binding.conversation &&
          item.folderId === binding.folder
        : item.id === binding.tab && item.isIndependentDraft
    )
}

async function findConversation(id: number) {
  const cached = useAppWorkspaceStore
    .getState()
    .conversations.find((row) => row.id === id)
  if (cached) return cached
  try {
    return (await getFolderConversation(id)).summary
  } catch (cause) {
    const error = extractAppCommandError(cause)
    // 仅在后端明确报告原会话已删除时允许重建。授权或网络失败不能覆盖绑定。
    if (
      error?.code === "database_error" &&
      error.detail?.endsWith(`Conversation not found: ${id}`)
    )
      return null
    throw cause
  }
}

async function resume(binding: Binding, current: () => boolean) {
  const id = binding.conversation
  if (!id) return
  const row = await findConversation(id)
  if (!current()) return
  if (!row) return "deleted"
  if (row.id !== id || row.folder_id !== binding.folder)
    throw Error("会话不属于当前工作区")
  useTabStore
    .getState()
    .openTab(
      row.folder_id,
      row.id,
      row.agent_type,
      true,
      row.title || undefined
    )
  if (activeTab()?.conversationId !== row.id)
    throw Error("无法打开会话，请先关闭部分标签")
}

function newDraft(target: SessionTarget, binding?: Binding) {
  const folder = useAppWorkspaceStore
    .getState()
    .allFolders.find((f) => f.id === target.project?.folderId)
  if (target.project && (!folder || folder.kind === "chat"))
    throw Error("项目目录不可用，请重新选择文件夹")
  const prefix = target.id.startsWith("bot:")
    ? "new-workbench-bot-"
    : "new-workbench-"
  const id = binding?.tab.startsWith(prefix)
    ? binding.tab
    : prefix + randomUUID()
  const opened = openWorkbenchDraft(id, target.label, {
    agent: target.agent,
    folderId: folder?.id,
    workingDir: folder?.path,
  })
  if (!opened) throw Error("无法新建草稿，请先关闭部分标签")
}

async function switchToBoundTab(
  target: SessionTarget,
  binding: Binding | undefined,
  current: () => boolean
) {
  const existing = findOpen(binding)
  if (existing) {
    useTabStore.getState().switchTab(existing.id)
    if (active() !== existing.id) return
  } else if (!binding?.conversation) newDraft(target, binding)
  else {
    const result = await resume(binding, current)
    if (result === "deleted" && current()) newDraft(target)
    else if (activeTab()?.conversationId !== binding.conversation) return
  }
  return activeTab()
}

export async function activateSession(
  scope: string,
  target: SessionTarget,
  current: () => boolean
) {
  const backend = getTransport()
  const before = active()
  const binding = readPreferences(scope).bindings[target.id]
  const valid = () => current() && getTransport() === backend
  if (!valid()) return null
  if (target.project && binding && binding.folder !== target.project.folderId)
    throw Error("项目关联的目录已变化")
  const tab = await switchToBoundTab(
    target,
    binding,
    () => valid() && active() === before
  )
  if (!valid() || !tab || tab.id !== active()) return null
  record(scope, target.id, tab)
  useTabStore.getState().syncActiveFolderId()
  return tab.id
}
