"use client"

import { useEffect, useEffectEvent, useRef } from "react"
import { isAgentType } from "@/lib/types"
import {
  ConversationShareProvider,
  useConversationShare,
} from "./conversation-share-context"
import { ConversationSharePanel } from "./conversation-share-panel"

export function NativeConversationShare({
  conversationId,
  agent,
  view,
}: {
  conversationId: number
  agent: string
  view: string
}) {
  if (
    !Number.isSafeInteger(conversationId) ||
    conversationId <= 0 ||
    !isAgentType(agent) ||
    !view
  )
    return null
  return (
    <ConversationShareProvider
      conversationId={conversationId}
      agentType={agent}
    >
      <ShareBridge view={view} />
      <div data-native-conversation-share>
        <ConversationSharePanel />
      </div>
      <style>{`html,body{border-radius:0;background:transparent!important} [data-native-conversation-share]{background:var(--background)} [data-native-conversation-share]>section[aria-label="选择分享内容"]{max-height:var(--native-share-max-height,400px);}`}</style>
    </ConversationShareProvider>
  )
}

function notify(view: string, value: Record<string, unknown>) {
  const host = window as Window & {
    ipc?: { postMessage: (data: string) => void }
  }
  host.ipc?.postMessage(JSON.stringify({ view, ...value }))
}

type Share = ReturnType<typeof useConversationShare>
type ShareState = NonNullable<Share>["state"] | undefined

function ShareBridge({ view }: { view: string }) {
  const share = useConversationShare()
  useOpenShare(share)
  useNativeSelection(share?.state, view)
  useNativeLayout(share?.state, view)
  return null
}

function useOpenShare(share: Share) {
  const opened = useRef(false)
  useEffect(() => {
    if (!share || opened.current) return
    opened.current = true
    share.start()
  }, [share])
}

function useNativeSelection(state: ShareState, view: string) {
  const hadState = useRef(false)
  const active = !!state
  const report = useEffectEvent(() => {
    if (!state) {
      if (hadState.current) notify(view, { action: "close" })
      return
    }
    hadState.current = true
    notify(view, {
      action: "selection",
      selected: [...state.ids],
      available: [...state.availableIDs],
      busy: !!state.status,
      result: !!state.result,
    })
  })
  useEffect(() => {
    report()
  }, [
    view,
    active,
    state?.ids,
    state?.availableIDs,
    state?.status,
    state?.result,
  ])
  const choose = useEffectEvent((event: Event) => {
    const request = (
      event as CustomEvent<{ view: string; ids: string[]; checked: boolean }>
    ).detail
    if (request?.view !== view || !state || state.status || state.result) return
    if (!Array.isArray(request.ids) || typeof request.checked !== "boolean")
      return
    state.toggleMessages(
      request.ids.filter(
        (id) => typeof id === "string" && state.availableIDs.has(id)
      ),
      request.checked
    )
  })
  useEffect(() => {
    window.addEventListener("gpui-share-selection", choose)
    return () => window.removeEventListener("gpui-share-selection", choose)
  }, [view])
}

function useNativeLayout(state: ShareState, view: string) {
  const inspect = useEffectEvent(() => {
    const section = document.querySelector('[aria-label="选择分享内容"]')
    const expanded = !!document.querySelector(
      '[role="dialog"][data-state="open"]'
    )
    const exit = document.querySelector<HTMLButtonElement>(
      '[aria-label="退出分享"]'
    )
    notify(view, {
      action: "layout",
      expanded,
      height: section?.getBoundingClientRect().height ?? 200,
      busy: !!state?.status || !!exit?.disabled,
    })
  })
  useEffect(() => {
    notify(view, { action: "ready" })
    const resize = new ResizeObserver(inspect)
    let section: Element | null = null
    const changed = () => {
      const next = document.querySelector('[aria-label="选择分享内容"]')
      if (next !== section) {
        if (section) resize.unobserve(section)
        section = next
        if (section) resize.observe(section)
      }
      inspect()
    }
    const observer = new MutationObserver(changed)
    observer.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ["data-state", "disabled"],
    })
    changed()
    return () => {
      observer.disconnect()
      resize.disconnect()
    }
  }, [view])
}
