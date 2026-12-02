"use client"

import { useCallback, useEffect, useRef } from "react"
import { toast } from "sonner"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import { useTabStore, useTabActions } from "@/contexts/tab-context"
import { useWorkbenchRoute } from "@/contexts/workbench-route-context"
import { isAgentType, type AgentType } from "@/lib/types"
import { openPendingSharedConversation } from "@/lib/conversation-share/open-conversation"
import { subscribeConversationTabLimit } from "@/lib/conversation-tab-preferences"
import { isDesktop } from "@/lib/transport"

/**
 * Handles `/workspace?folderId=X&conversationId=Y&agent=Z` URLs.
 * Runs once after both folders and tabs have hydrated.
 */
export function DeepLinkBootstrap() {
  const foldersHydrated = useAppWorkspaceStore((s) => s.foldersHydrated)
  const tabsHydrated = useTabStore((s) => s.tabsHydrated)
  const { openTab } = useTabActions()
  const ranRef = useRef(false)
  const tabCount = useTabStore((state) => state.rawTabs.length)

  useEffect(() => {
    if (!tabsHydrated || !foldersHydrated || !isDesktop()) return
    const open = () => {
      try {
        openPendingSharedConversation()
      } catch {
        toast.error("无法打开分享草稿", {
          id: "conversation-share-open",
          action: { label: "重试", onClick: open },
        })
      }
    }
    open()
    return subscribeConversationTabLimit(open)
  }, [foldersHydrated, tabsHydrated, tabCount])

  useEffect(() => {
    if (ranRef.current) return
    if (!foldersHydrated || !tabsHydrated) return
    ranRef.current = true

    if (typeof window === "undefined") return

    const params = new URLSearchParams(window.location.search)
    const rawFolderId = params.get("folderId")
    const rawConversationId = params.get("conversationId")
    const rawAgent = params.get("agent")

    if (!rawFolderId && !rawConversationId) return

    const clearUrl = () => {
      try {
        const remaining = new URLSearchParams(window.location.search)
        for (const key of ["folderId", "conversationId", "agent"])
          remaining.delete(key)
        const suffix = remaining.toString()
        window.history.replaceState(
          {},
          "",
          suffix ? `/workspace?${suffix}` : "/workspace"
        )
      } catch {
        /* ignore */
      }
    }

    void (async () => {
      try {
        const folderId = rawFolderId ? Number(rawFolderId) : null
        const conversationId = rawConversationId
          ? Number(rawConversationId)
          : null

        if (folderId == null || !Number.isFinite(folderId)) return
        if (conversationId == null || !Number.isFinite(conversationId)) return
        if (!isAgentType(rawAgent)) return

        // Read at run time: this effect fires once when hydration completes,
        // and getState() sees exactly the lists as of that moment.
        const { folders, addFolderToWorkspaceById } =
          useAppWorkspaceStore.getState()

        let folder = folders.find((f) => f.id === folderId)
        if (!folder) {
          try {
            folder = await addFolderToWorkspaceById(folderId)
          } catch (err) {
            console.error("[DeepLinkBootstrap] open folder failed:", err)
            toast.error("Unable to open linked folder")
            return
          }
        }

        if (!hasLinkedConversation(folderId, conversationId, rawAgent)) {
          await useAppWorkspaceStore.getState().refreshConversations()
        }
        const hasConv = hasLinkedConversation(
          folderId,
          conversationId,
          rawAgent
        )
        if (!hasConv) {
          toast.error("Linked conversation not found")
          return
        }

        openTab(folderId, conversationId, rawAgent, true)
      } finally {
        clearUrl()
      }
    })()
  }, [foldersHydrated, tabsHydrated, openTab])

  return null
}

type FocusRequest = {
  folderId: number
  conversationId: number
  agent: AgentType
}

function hasLinkedConversation(
  folderId: number,
  conversationId: number,
  agent: AgentType
) {
  return useAppWorkspaceStore
    .getState()
    .conversations.some(
      (c) =>
        c.id === conversationId &&
        c.folder_id === folderId &&
        c.agent_type === agent
    )
}

/**
 * Live counterpart to {@link DeepLinkBootstrap}: listens for a native window's
 * `workspace://focus-conversation` request (emitted by the `focus_conversation`
 * command after bringing its workspace forward) and opens the conversation
 * via `openTab` — no URL reload, so in-memory tab/session state survives.
 *
 * Latest workspace state is held in a ref so the single subscription always
 * sees fresh state without re-subscribing on every change. A request that
 * arrives before folders/tabs hydrate is queued and replayed.
 */
export function ConversationFocusBridge() {
  const foldersHydrated = useAppWorkspaceStore((s) => s.foldersHydrated)
  const tabsHydrated = useTabStore((s) => s.tabsHydrated)
  const { openTab } = useTabActions()
  const { openConversations } = useWorkbenchRoute()

  // Workspace state is read via getState() at attempt time; only the tab
  // half still needs a ref mirror (it lives in a context, not a store).
  const stateRef = useRef({ tabsHydrated, openTab, openConversations })
  useEffect(() => {
    stateRef.current = { tabsHydrated, openTab, openConversations }
  }, [tabsHydrated, openTab, openConversations])

  // Holds the latest focus request until the workspace has hydrated. The event
  // is one-shot, so a request during startup/reload (before folders &
  // tabs hydrate) must not be dropped — replay it once hydration completes.
  const pendingRef = useRef<FocusRequest | null>(null)

  const attempt = useCallback(() => {
    const req = pendingRef.current
    if (!req) return
    const workspace = useAppWorkspaceStore.getState()
    if (!workspace.foldersHydrated || !stateRef.current.tabsHydrated) return // wait for hydration
    // One-shot after hydration (mirrors DeepLinkBootstrap): clear before the
    // async work so a later state change can't double-open.
    pendingRef.current = null
    void (async () => {
      // Ensure the folder is in the workspace so the tab has a home.
      if (!workspace.folders.some((f) => f.id === req.folderId)) {
        try {
          await workspace.addFolderToWorkspaceById(req.folderId)
        } catch (err) {
          console.error("[ConversationFocusBridge] open folder failed:", err)
          return
        }
      }
      // The event is backend-originated for a live session, so the conversation
      // exists; open the tab directly and let its title/content hydrate. We do
      // NOT gate on the conversations list — it loads independently of folders,
      // and waiting on it (without a ready flag) would drop the request.
      stateRef.current.openTab(
        req.folderId,
        req.conversationId,
        req.agent,
        true
      )
      stateRef.current.openConversations()
    })()
  }, [])

  // Replay a queued request once hydration flips ready.
  useEffect(() => {
    attempt()
  }, [foldersHydrated, tabsHydrated, attempt])

  useEffect(() => {
    let dispose: (() => void) | null = null
    let cancelled = false

    void (async () => {
      try {
        const { getShellTransport } = await import("@/lib/transport")
        const off = await getShellTransport().subscribe<{
          folderId?: number
          conversationId?: number
          agent?: string
        }>("workspace://focus-conversation", (payload) => {
          const folderId = Number(payload?.folderId)
          const conversationId = Number(payload?.conversationId)
          const agent = payload?.agent
          if (
            !Number.isFinite(folderId) ||
            !Number.isFinite(conversationId) ||
            !isAgentType(agent)
          ) {
            return
          }
          pendingRef.current = { folderId, conversationId, agent }
          attempt()
        })
        if (cancelled) off()
        else dispose = off
      } catch (err) {
        console.warn("[ConversationFocusBridge] subscription failed:", err)
      }
    })()

    return () => {
      cancelled = true
      if (dispose) dispose()
    }
  }, [attempt])

  return null
}
