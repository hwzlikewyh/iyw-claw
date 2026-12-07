"use client"
import { useRef, useState } from "react"
import { Pencil } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import type { ForkTarget } from "@/lib/api"

export interface EditablePrompt {
  target: ForkTarget
  turnId: string
  originalText: string
}

export function EditSentMessage({
  prompt,
  disabled,
  submit,
}: {
  prompt: EditablePrompt
  disabled: boolean
  submit: (target: ForkTarget) => Promise<boolean>
}) {
  const t = useTranslations("ConversationFeatures")
  const [editing, setEditing] = useState(false)
  const [text, setText] = useState("")
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState("")
  const lock = useRef(false)
  if (!editing)
    return (
      <div className="flex justify-end">
        <Button
          type="button"
          size="sm"
          variant="ghost"
          disabled={disabled}
          onClick={() => {
            setText(prompt.originalText)
            setError("")
            setEditing(true)
          }}
        >
          <Pencil className="size-3" />
          {t("edit")}
        </Button>
      </div>
    )
  const send = async () => {
    if (lock.current || disabled || !text.trim()) return
    lock.current = true
    setBusy(true)
    setError("")
    try {
      if (
        await submit({
          ...prompt.target,
          edit: {
            turnId: prompt.turnId,
            originalText: prompt.originalText,
            text,
          },
        })
      )
        setEditing(false)
      else setError(t("busy"))
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      lock.current = false
      setBusy(false)
    }
  }
  return (
    <div className="ml-auto max-w-2xl space-y-2 rounded-md border p-3">
      <textarea
        aria-label={t("edit")}
        autoFocus
        className="min-h-24 w-full rounded-md border p-2"
        value={text}
        disabled={busy}
        onChange={(e) => setText(e.target.value)}
      />
      <p className="text-xs text-muted-foreground">{t("editHint")}</p>
      {error && <p role="alert">{error}</p>}
      <div className="flex justify-end gap-2">
        <Button
          variant="ghost"
          size="sm"
          disabled={busy}
          onClick={() => setEditing(false)}
        >
          {t("cancel")}
        </Button>
        <Button
          size="sm"
          disabled={disabled || busy || !text.trim()}
          onClick={() => void send()}
        >
          {t("resend")}
        </Button>
      </div>
    </div>
  )
}
