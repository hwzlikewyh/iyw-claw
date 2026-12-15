"use client"

import { useEffect, useRef, useState } from "react"
import { Check, Copy } from "lucide-react"
import { useTranslations } from "next-intl"
import { MessageAction } from "@/components/ai-elements/message"
import { copyTextToClipboard } from "@/lib/utils"

const COPIED_MS = 2000

export function MessageCopyAction({
  text,
  className,
}: {
  text: string
  className?: string
}) {
  const t = useTranslations("Folder.chat.messageList")
  const [copied, setCopied] = useState(false)
  const timer = useRef<number | undefined>(undefined)
  useEffect(() => () => window.clearTimeout(timer.current), [])

  async function copy() {
    if (copied || !text.trim() || !(await copyTextToClipboard(text))) return
    setCopied(true)
    window.clearTimeout(timer.current)
    timer.current = window.setTimeout(() => setCopied(false), COPIED_MS)
  }

  return (
    <MessageAction
      className={className}
      tooltip={t(copied ? "copied" : "copyMessage")}
      disabled={!text.trim()}
      onClick={() => void copy()}
      size="icon-xs"
    >
      {copied ? <Check className="size-3" /> : <Copy className="size-3" />}
    </MessageAction>
  )
}
