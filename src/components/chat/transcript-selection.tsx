"use client"

import { useEffect, useRef, useState, type ReactNode } from "react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"

export function TranscriptSelection({
  children,
  onAction,
}: {
  children: ReactNode
  onAction?: (text: string, verify: boolean) => void
}) {
  const t = useTranslations("ConversationFeatures")
  const container = useRef<HTMLDivElement>(null)
  const [quote, setQuote] = useState("")
  useEffect(() => {
    if (!onAction) return
    const update = () => {
      const s = window.getSelection()
      const el = container.current
      const selected =
        s &&
        !s.isCollapsed &&
        el?.contains(s.anchorNode) &&
        el.contains(s.focusNode)
          ? s.toString().trim()
          : ""
      setQuote(selected.length <= 30000 ? selected : "")
    }
    document.addEventListener("selectionchange", update)
    return () => document.removeEventListener("selectionchange", update)
  }, [onAction])
  return (
    <div className="relative flex min-h-24 flex-1 flex-col">
      <div ref={container} className="min-h-0 flex-1 overflow-auto">
        {children}
      </div>
      {onAction && quote && (
        <div className="absolute bottom-2 right-3 z-10 flex gap-1 rounded-md border bg-popover p-1 shadow">
          {(["askSelection", "verifySelection"] as const).map((key) => (
            <Button
              key={key}
              type="button"
              size="sm"
              variant="ghost"
              onPointerDown={(event) => event.preventDefault()}
              onClick={() => {
                onAction(quote, key === "verifySelection")
                setQuote("")
              }}
            >
              {t(key)}
            </Button>
          ))}
        </div>
      )}
    </div>
  )
}
