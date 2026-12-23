"use client"

import { useTranslations } from "next-intl"
import { useBrowser } from "@/contexts/browser-context"
import { useInteractivePage } from "@/contexts/interactive-page-context"
import { useTabStore } from "@/contexts/tab-context"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import { useWorkspaceActions } from "@/contexts/workspace-context"
import { useIsMobile } from "@/hooks/use-mobile"
import { waitForSessionDraft } from "@/lib/session-attachment-events"
import { getTransport, type Transport } from "@/lib/transport"

export function useMarketDraft() {
  const { openConversations } = useWorkbenchRoute()
  const { activateConversationPane } = useWorkspaceActions()
  const { isOpen: pageOpen, closePanel } = useInteractivePage()
  const { isOpen: browserOpen, closeBrowser } = useBrowser()
  const isMobile = useIsMobile()
  const t = useTranslations("ConnectorMarket")

  return async (tabId: string, transport: Transport, insert: () => boolean) => {
    const isCurrent = () =>
      useTabStore.getState().activeTabId === tabId &&
      getTransport() === transport
    if (!isCurrent()) return false
    if (isMobile && pageOpen) closePanel()
    if (isMobile && browserOpen) void closeBrowser()
    activateConversationPane()
    openConversations()
    // 编辑器挂载后还要恢复已有草稿，提前插入的内容可能被覆盖。
    const ready = await waitForSessionDraft(tabId)
    if (!isCurrent()) return false
    if (!ready || !insert()) {
      const error = new Error(t("referenceDraftFailed"))
      error.name = ready ? "DraftInsertionRejected" : "DraftReadyTimeout"
      throw error
    }
    return true
  }
}
