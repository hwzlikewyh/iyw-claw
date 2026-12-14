"use client"

import { useState, type FormEvent } from "react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { createBotGroupTopic } from "@/lib/bot-group-api"
import { toErrorMessage } from "@/lib/app-error"
import type { BotGroupTopic } from "@/lib/types"

interface BotGroupTopicDialogProps {
  open: boolean
  groupId: number
  onOpenChange: (open: boolean) => void
  onCreated: (topic: BotGroupTopic) => void
}

export function BotGroupTopicDialog({
  open,
  groupId,
  onOpenChange,
  onCreated,
}: BotGroupTopicDialogProps) {
  const t = useTranslations("BotGroups")
  const [title, setTitle] = useState("")
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const save = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    setSaving(true)
    setError(null)
    try {
      const topic = await createBotGroupTopic(groupId, title)
      onCreated(topic)
      setTitle("")
      onOpenChange(false)
    } catch (cause) {
      setError(toErrorMessage(cause))
    } finally {
      setSaving(false)
    }
  }
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-sm">
        <DialogHeader>
          <DialogTitle>{t("newTopic")}</DialogTitle>
        </DialogHeader>
        <form className="space-y-4" onSubmit={save}>
          <div className="grid gap-2">
            <Label htmlFor="topic-title">{t("topicTitle")}</Label>
            <Input
              id="topic-title"
              value={title}
              maxLength={80}
              onChange={(event) => setTitle(event.target.value)}
              required
            />
          </div>
          {error ? (
            <p role="alert" className="text-sm text-destructive">
              {error}
            </p>
          ) : null}
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              onClick={() => onOpenChange(false)}
            >
              {t("cancel")}
            </Button>
            <Button type="submit" disabled={saving}>
              {saving ? t("saving") : t("create")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
