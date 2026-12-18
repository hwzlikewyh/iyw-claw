"use client"

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react"
import { useTabStore } from "@/stores/tab-store"
import { useBrowser } from "@/contexts/browser-context"
import { useInteractivePage } from "@/contexts/interactive-page-context"
import { onTransportChange } from "@/lib/transport"
import { useBrandVisibility } from "@/lib/brand-visibility"
import type { ArtworkResult } from "@/components/files/artwork/generated-artwork"
import type { TaskArtifactInfo } from "@/lib/api"
import type { AuxPanelTab } from "./aux-panel-context"

type Selection =
  | { results: ArtworkResult[]; index: number }
  | { file: TaskArtifactInfo }
type Options = { conversationId?: number; automatic?: boolean }
type OpenArtwork = (selection: Selection, options?: Options) => void
interface ActiveArtwork {
  scope: number | null | undefined
  selection: Selection
  close: () => void
}
const OpenContext = createContext<OpenArtwork | null>(null)
const SelectionContext = createContext<ActiveArtwork | null>(null)

export const useArtworkOpener = () => useContext(OpenContext)
export const useActiveArtwork = () => useContext(SelectionContext)

interface ProviderProps {
  children: ReactNode
  openTab: (tab: AuxPanelTab) => void
  activeTab: AuxPanelTab
  isOpen: boolean
}

function activeConversation() {
  const state = useTabStore.getState()
  return state.tabs.find((tab) => tab.id === state.activeTabId)?.conversationId
}

export function ArtworkPanelProvider({
  children,
  openTab,
  activeTab,
  isOpen,
}: ProviderProps) {
  const enabled = useBrandVisibility()("aux-panel")
  const scope = useTabStore(
    (s) => s.tabs.find((tab) => tab.id === s.activeTabId)?.conversationId
  )
  const { isOpen: browser, closeBrowser } = useBrowser()
  const { isOpen: page, closePanel } = useInteractivePage()
  const [active, setActive] = useState<ActiveArtwork | null>(null)
  const lastOpened = useRef<string | null>(null)
  const close = useCallback(() => setActive(null), [])
  useEffect(() => onTransportChange(close), [close])
  const shown =
    enabled && isOpen && activeTab === "artifacts" && active?.scope === scope
  const open = useCallback<OpenArtwork>(
    (selection, options) => {
      if (
        options?.conversationId !== undefined &&
        options.conversationId !== activeConversation()
      )
        return
      if (options?.automatic) {
        if (
          browser ||
          page ||
          (isOpen && activeTab !== "home" && activeTab !== "artifacts")
        )
          return
        const key = JSON.stringify([options.conversationId, selection])
        if (lastOpened.current === key) return
        lastOpened.current = key
      }
      if (browser) void closeBrowser()
      if (page) closePanel()
      setActive({ scope: activeConversation(), selection, close })
      openTab("artifacts")
    },
    [activeTab, browser, close, closeBrowser, closePanel, isOpen, openTab, page]
  )
  return (
    <OpenContext.Provider value={enabled ? open : null}>
      <SelectionContext.Provider value={shown ? active : null}>
        {children}
      </SelectionContext.Provider>
    </OpenContext.Provider>
  )
}
