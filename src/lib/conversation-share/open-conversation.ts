import { canOpenConversationTab } from "@/lib/conversation-tab-preferences"
import {
  buildNewConversationDraftStorageKey,
  loadMessageInputDraftV2,
  persistMessageInputDraftV2Now,
} from "@/lib/message-input-draft"
import { useTabStore } from "@/stores/tab-store"
import { clearSharedPrompt, pendingSharedPrompt } from "./prompt-draft"

export function openPendingSharedConversation(): void {
  const request = pendingSharedPrompt()
  if (!request) return
  const tabs = useTabStore.getState()
  if (!canOpenConversationTab(tabs.rawTabs.length)) return
  const key = buildNewConversationDraftStorageKey(request.id)
  if (request.text && !loadMessageInputDraftV2(key)) {
    // 分享中的文本按字面进入输入框，保留空行。
    const content = request.text.split(/\r\n?|\n/).map((line) => ({
      type: "paragraph",
      content: line ? [{ type: "text", text: line }] : [],
    }))
    persistMessageInputDraftV2Now(key, { type: "doc", content })
  }
  tabs.openChatModeTab({
    independentDraft: { id: request.id, agentType: request.agentType },
  })
  if (useTabStore.getState().rawTabs.some((tab) => tab.id === request.id)) {
    clearSharedPrompt()
  }
}
