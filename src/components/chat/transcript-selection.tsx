"use client"

import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react"
import { createPortal } from "react-dom"
import { useTranslations } from "next-intl"
import { selectedReplySource } from "@/lib/reply-verification"
import type { ReplyAnchor } from "@/lib/side-question"
import { Button } from "@/components/ui/button"

const MAX_QUOTE_LENGTH = 30000
const TOOLBAR_WIDTH = 280
const TOOLBAR_HEIGHT = 44
const EDGE_GAP = 8
interface SelectedPassage {
  text: string
  source?: ReplyAnchor
  left: number
  top: number
}
export type SelectionAction = (
  text: string,
  verify: boolean,
  source?: ReplyAnchor
) => void

function editableNode(node: Node | null) {
  const element = node instanceof Element ? node : node?.parentElement
  return !!element?.closest('input, textarea, [contenteditable="true"]')
}

function selectedRange(container: HTMLElement) {
  const selection = window.getSelection()
  if (
    !selection?.rangeCount ||
    selection.isCollapsed ||
    !container.contains(selection.anchorNode) ||
    !container.contains(selection.focusNode) ||
    editableNode(selection.anchorNode) ||
    editableNode(selection.focusNode)
  )
    return null
  const text = selection.toString().trim()
  if (!text || text.length > MAX_QUOTE_LENGTH) return null
  const bounds = container.getBoundingClientRect()
  const rect = Array.from(selection.getRangeAt(0).getClientRects()).find(
    (r) =>
      r.bottom > Math.max(bounds.top, 0) &&
      r.top < Math.min(bounds.bottom, innerHeight) &&
      r.width > 0
  )
  const common = selection.getRangeAt(0).commonAncestorContainer
  const source = selectedReplySource(common, container)
  return rect ? { text, rect, source } : null
}

function readPassage(
  container: HTMLElement,
  toolbar: HTMLElement | null
): SelectedPassage | null {
  const selected = selectedRange(container)
  if (!selected) return null
  const width = toolbar?.offsetWidth || TOOLBAR_WIDTH
  const height = toolbar?.offsetHeight || TOOLBAR_HEIGHT
  const { text, rect } = selected
  const above = rect.top - height - EDGE_GAP
  return {
    text,
    source: selected.source,
    left: Math.max(
      EDGE_GAP,
      Math.min(rect.left, innerWidth - width - EDGE_GAP)
    ),
    top: Math.max(
      EDGE_GAP,
      Math.min(
        above >= EDGE_GAP ? above : rect.bottom + EDGE_GAP,
        innerHeight - height - EDGE_GAP
      )
    ),
  }
}

function usePassage(
  container: RefObject<HTMLDivElement | null>,
  enabled: boolean
) {
  const toolbar = useRef<HTMLDivElement | null>(null)
  const [passage, setPassage] = useState<SelectedPassage | null>(null)
  const toolbarRef = useCallback(
    (node: HTMLDivElement | null) => {
      toolbar.current = node
      if (node && container.current)
        setPassage(readPassage(container.current, node))
    },
    [container]
  )
  useEffect(() => {
    if (!enabled) return
    let frame = 0
    const update = (event: Event) => {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => {
        if (
          event.type === "selectionchange" &&
          toolbar.current?.contains(document.activeElement)
        )
          return
        setPassage(
          container.current
            ? readPassage(container.current, toolbar.current)
            : null
        )
      })
    }
    const dismiss = (event: KeyboardEvent) => {
      if (event.key === "Escape" && passage) {
        setPassage(null)
        window.getSelection()?.removeAllRanges()
      }
    }
    document.addEventListener("selectionchange", update)
    document.addEventListener("scroll", update, true)
    window.addEventListener("resize", update)
    document.addEventListener("keydown", dismiss)
    return () => {
      cancelAnimationFrame(frame)
      document.removeEventListener("selectionchange", update)
      document.removeEventListener("scroll", update, true)
      window.removeEventListener("resize", update)
      document.removeEventListener("keydown", dismiss)
    }
  }, [container, enabled, passage])
  return { passage, setPassage, toolbarRef }
}

function SelectionActions({
  passage,
  toolbarRef,
  onAction,
}: {
  passage: SelectedPassage
  toolbarRef: (node: HTMLDivElement | null) => void
  onAction: SelectionAction
}) {
  const t = useTranslations("ConversationFeatures")
  return createPortal(
    <div
      ref={toolbarRef}
      role="group"
      aria-label={t("selectionActions")}
      className="fixed z-50 flex max-w-[calc(100vw-1rem)] gap-1 rounded-md border bg-popover p-1 shadow-md"
      style={{ left: passage.left, top: passage.top }}
    >
      {(["askSelection", "verifySelection"] as const)
        .filter((key) => key === "askSelection" || passage.source)
        .map((key) => (
          <Button
            key={key}
            type="button"
            size="sm"
            variant="ghost"
            onPointerDown={(event) => event.preventDefault()}
            onClick={() =>
              onAction(passage.text, key === "verifySelection", passage.source)
            }
          >
            {t(key)}
          </Button>
        ))}
    </div>,
    document.body
  )
}

export function TranscriptSelection({
  children,
  onAction,
}: {
  children: ReactNode
  onAction?: SelectionAction
}) {
  const container = useRef<HTMLDivElement>(null)
  const { passage, setPassage, toolbarRef } = usePassage(container, !!onAction)
  return (
    <div ref={container} className="relative flex min-h-0 flex-1 flex-col">
      {children}
      {onAction && passage && (
        <SelectionActions
          passage={passage}
          toolbarRef={toolbarRef}
          onAction={(text, verify, source) => {
            setPassage(null)
            window.getSelection()?.removeAllRanges()
            onAction(text, verify, source)
          }}
        />
      )}
    </div>
  )
}
