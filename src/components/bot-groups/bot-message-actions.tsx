"use client"

import { useRef, useState } from "react"
import { ArrowUpToLine, Pencil, RotateCcw, TextQuote } from "lucide-react"
import { useTranslations } from "next-intl"
import { MessageAction, MessageActions } from "@/components/ai-elements/message"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { Textarea } from "@/components/ui/textarea"
import { MessageCopyAction } from "@/components/message/message-copy-action"
import { unescapeComposerText } from "@/lib/composer-copy-text"
import type { BotGroupMessage } from "@/lib/types"

export const botMessageAnchor = (id: number) => "topic-message-" + id

export function jumpToBotMessage(id: number) {
  const row = document.getElementById(botMessageAnchor(id))
  row?.scrollIntoView({ block: "center" })
  row?.focus({ preventScroll: true })
}

export function quoteBotMessage(message: BotGroupMessage, author: string) {
  const text = message.content.trim()
  return (
    [author, ...text.split(/\r?\n/)].map((line) => "> " + line).join("\n") +
    "\n\n"
  )
}

export interface BotMessageControls {
  onQuote?: () => void
  onReplay?: (content?: string) => Promise<boolean>
  onJump?: () => void
  busy?: boolean
}

export function replayControls(
  message: BotGroupMessage,
  root: BotGroupMessage | undefined,
  options: {
    send?: (id: number, content?: string) => Promise<boolean>
    quote?: () => void
    jump?: () => void
    busy: boolean
  }
): BotMessageControls {
  const { send } = options
  return {
    onQuote: options.quote,
    onJump:
      root && root.id !== message.id
        ? (options.jump ?? (() => jumpToBotMessage(root.id)))
        : undefined,
    onReplay: root && send ? (content) => send(root.id, content) : undefined,
    busy: options.busy,
  }
}

export function BotMessageActions({
  message,
  controls,
  className,
}: {
  message: BotGroupMessage
  controls?: BotMessageControls
  className?: string
}) {
  const t = useTranslations("BotGroups")
  const edits = useTranslations("ConversationFeatures")
  const user = message.senderKind === "user"
  const text = user ? unescapeComposerText(message.content) : message.content
  return (
    <MessageActions className={className}>
      <MessageCopyAction text={text} />
      <ReferenceActions controls={controls} />
      {controls?.onReplay && (
        <MessageAction
          size="icon-xs"
          tooltip={t("retryReply")}
          disabled={controls.busy}
          onClick={() => void controls.onReplay?.()}
        >
          <RotateCcw className="size-3" />
        </MessageAction>
      )}
      {user && controls?.onReplay && (
        <EditBotMessage
          text={message.content}
          busy={controls.busy}
          submit={controls.onReplay}
          label={edits("edit")}
        />
      )}
    </MessageActions>
  )
}

interface EditProps {
  text: string
  label: string
  submit: (text: string) => Promise<boolean>
  busy?: boolean
}

function EditBotMessage(props: EditProps) {
  const { text, label, busy } = props
  const t = useTranslations("BotGroups")
  const editor = useEditDraft(props.submit, busy)
  const { draft, setDraft, open, error, resend, saving, lock } = editor
  return (
    <>
      <MessageAction
        size="icon-xs"
        tooltip={label}
        disabled={busy}
        onClick={() => open(text)}
      >
        <Pencil className="size-3" />
      </MessageAction>
      <Dialog
        open={draft !== null}
        onOpenChange={(open) => !open && !lock.current && setDraft(null)}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{label}</DialogTitle>
          </DialogHeader>
          <p className="text-xs text-muted-foreground">{t("replayScope")}</p>
          <Textarea
            aria-label={label}
            rows={5}
            maxLength={20_000}
            value={draft ?? ""}
            onChange={(event) => setDraft(event.target.value)}
          />
          {error && <ReplayError />}
          <EditButtons
            saving={saving}
            disabled={busy || !draft?.trim()}
            onCancel={() => setDraft(null)}
            onSend={() => void resend()}
          />
        </DialogContent>
      </Dialog>
    </>
  )
}

function ReferenceActions({ controls }: { controls?: BotMessageControls }) {
  const t = useTranslations("BotGroups")
  const chat = useTranslations("Folder.chat.messageList")
  return (
    <>
      {controls?.onQuote && (
        <MessageAction
          size="icon-xs"
          tooltip={t("quoteMessage")}
          onClick={controls.onQuote}
        >
          <TextQuote className="size-3" />
        </MessageAction>
      )}
      {controls?.onJump && (
        <MessageAction
          size="icon-xs"
          tooltip={chat("jumpToPreviousUserMessage")}
          onClick={controls.onJump}
        >
          <ArrowUpToLine className="size-3" />
        </MessageAction>
      )}
    </>
  )
}

function useEditDraft(
  submit: (text: string) => Promise<boolean>,
  busy?: boolean
) {
  const [draft, setDraft] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState(false)
  const lock = useRef(false)
  async function resend() {
    if (busy || lock.current || !draft?.trim()) return
    lock.current = true
    setSaving(true)
    setError(false)
    try {
      if (await submit(draft.trim())) setDraft(null)
      else setError(true)
    } finally {
      lock.current = false
      setSaving(false)
    }
  }

  const open = (text: string) => {
    setError(false)
    setDraft(text)
  }
  return { draft, setDraft, open, error, resend, saving, lock }
}

function EditButtons({
  saving,
  disabled,
  onCancel,
  onSend,
}: {
  saving: boolean
  disabled: boolean
  onCancel: () => void
  onSend: () => void
}) {
  const t = useTranslations("BotGroups")
  return (
    <DialogFooter>
      <Button variant="outline" disabled={saving} onClick={onCancel}>
        {t("cancel")}
      </Button>
      <Button disabled={saving || disabled} onClick={onSend}>
        {t("send")}
      </Button>
    </DialogFooter>
  )
}

function ReplayError() {
  const t = useTranslations("BotGroups")
  return (
    <p role="alert" className="text-sm text-destructive">
      {t("replayFailed")}
    </p>
  )
}
