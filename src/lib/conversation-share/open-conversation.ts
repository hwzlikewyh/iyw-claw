import { createChatConversation } from "@/lib/api"
import { canOpenConversationTab } from "@/lib/conversation-tab-preferences"
import {
  buildConversationDraftStorageKey,
  loadMessageInputDraftV2,
  persistMessageInputDraftV2Now,
} from "@/lib/message-input-draft"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import { useTabStore } from "@/stores/tab-store"
import {
  clearSharedPrompt,
  pendingSharedPrompt,
  saveSharedPrompt,
  type SharedDraft,
} from "./prompt-draft"

let opening: Promise<void> | undefined
let lastCreation:
  | { requestId: string; conversationId: number; folderId: number }
  | undefined

async function ensureConversation(request: SharedDraft, title?: string) {
  if (request.created) return request.created
  const workspace = useAppWorkspaceStore.getState()
  // 保留已创建的会话 ID，打开标签或写入提示词失败后继续同一会话。
  if (lastCreation?.requestId !== request.id) {
    const result = await createChatConversation(request.agentType, title)
    lastCreation = {
      requestId: request.id,
      conversationId: result.conversationId,
      folderId: result.folderId,
    }
    workspace.upsertFolder(result.folder)
    void workspace.refreshConversations()
    console.info("[ConversationShare] created conversation", {
      conversationId: result.conversationId,
    })
  }
  const { conversationId, folderId } = lastCreation
  const created = { conversationId, folderId }
  saveSharedPrompt({ ...request, created })
  return created
}

async function openConversation(request: SharedDraft) {
  const tabs = useTabStore.getState()
  if (!canOpenConversationTab(tabs.rawTabs.length)) return
  const title = request.title || request.text.split("\n", 1)[0] || undefined
  const { conversationId, folderId } = await ensureConversation(request, title)
  const key = buildConversationDraftStorageKey(conversationId)
  if (request.text && !loadMessageInputDraftV2(key)) {
    // 分享中的文本按字面进入输入框，保留空行。
    const content = request.text.split(/\r\n?|\n/).map((line) => ({
      type: "paragraph",
      content: line ? [{ type: "text", text: line }] : [],
    }))
    persistMessageInputDraftV2Now(key, { type: "doc", content })
  }
  tabs.openTab(folderId, conversationId, request.agentType, true, title)
  if (
    useTabStore
      .getState()
      .rawTabs.some(
        (tab) =>
          tab.folderId === folderId && tab.conversationId === conversationId
      )
  ) {
    clearSharedPrompt()
    lastCreation = undefined
  }
}

export async function openPendingSharedConversation(): Promise<void> {
  if (opening) return opening
  const request = pendingSharedPrompt()
  if (!request) return
  opening = openConversation(request).finally(() => {
    opening = undefined
  })
  return opening
}
