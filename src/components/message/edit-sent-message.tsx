"use client"
import { useLayoutEffect, useRef, useState } from "react"
import { Pencil } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { MessageAction } from "@/components/ai-elements/message"
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import type { ForkTarget } from "@/lib/api"

export interface EditablePrompt {
  resolve?: () => Promise<
    Pick<EditablePrompt, "target" | "turnId" | "originalText">
  >
  target: ForkTarget
  turnId: string
  originalText: string
  hasAttachments: boolean
}

export function EditSentMessage({
  prompt,
  disabled,
  submit,
}: {
  prompt?: EditablePrompt
  disabled: boolean
  submit: (target: ForkTarget) => Promise<boolean>
}) {
  const t = useTranslations("ConversationFeatures")
  const [editing, setEditing] = useState(false)
  const [text, setText] = useState("")
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState("")
  const lock = useRef(false)
  const current = useRef({ prompt, disabled, submit })
  useLayoutEffect(() => {
    current.current = { prompt, disabled, submit }
    return () => {
      current.current = { prompt: undefined, disabled: true, submit }
    }
  }, [prompt, disabled, submit])
  const send = async () => {
    if (
      !prompt ||
      lock.current ||
      disabled ||
      (!text.trim() && !prompt.hasAttachments)
    )
      return
    lock.current = true
    setBusy(true)
    setError("")
    try {
      const saved = prompt.resolve ? await prompt.resolve() : prompt
      const latest = current.current
      if (
        latest.disabled ||
        latest.prompt?.turnId !== prompt.turnId ||
        latest.prompt.target.sessionId !== prompt.target.sessionId
      ) {
        setError(t("busy"))
        return
      }
      if (
        await latest.submit({
          ...saved.target,
          edit: {
            turnId: saved.turnId,
            originalText: saved.originalText,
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
    <>
      <MessageAction
        tooltip={t(!prompt ? "editUnavailable" : disabled ? "busy" : "edit")}
        aria-label={t("edit")}
        size="icon-xs"
        className="self-end opacity-0 transition-opacity group-hover/user-msg:opacity-100 focus-visible:opacity-100"
        aria-disabled={disabled || !prompt}
        onClick={() => {
          if (!prompt || disabled) return
          setText(prompt.originalText)
          setError("")
          setEditing(true)
        }}
      >
        <Pencil className="size-3" />
      </MessageAction>
      <Dialog
        open={editing}
        onOpenChange={(open) => {
          if (!lock.current) setEditing(open)
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t("edit")}</DialogTitle>
          </DialogHeader>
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
              disabled={
                disabled || busy || (!text.trim() && !prompt?.hasAttachments)
              }
              onClick={() => void send()}
            >
              {t("resend")}
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </>
  )
}
