"use client"

import { useId, useState } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"

import { Switch } from "@/components/ui/switch"
import { updateChatChannel } from "@/lib/api"
import { toErrorMessage } from "@/lib/app-error"
import { readGroupAutoReplyEnabled } from "@/lib/chat-channel-config"
import type { ChatChannelInfo } from "@/lib/types"

export function GroupAutoReplySetting({
  channel,
  onSaved,
}: {
  channel: ChatChannelInfo
  onSaved: (channel: ChatChannelInfo) => void
}) {
  const t = useTranslations("ChatChannelSettings")
  const id = useId()
  const [saving, setSaving] = useState(false)
  const enabled = readGroupAutoReplyEnabled(channel.config_json)

  async function save(next: boolean) {
    setSaving(true)
    try {
      const updated = await updateChatChannel({
        id: channel.id,
        configPatchJson: JSON.stringify({ groupAutoReplyEnabled: next }),
      })
      onSaved(updated)
      if (readGroupAutoReplyEnabled(updated.config_json) !== next) {
        toast.error(t("saveFailed"))
      }
    } catch (error) {
      toast.error(toErrorMessage(error))
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="mt-2 space-y-1">
      <div className="flex items-center gap-2">
        <label htmlFor={id} className="text-xs font-medium">
          {t("groupAutoReply")}
        </label>
        {enabled === null ? (
          <span className="text-xs text-destructive">{t("loadFailed")}</span>
        ) : (
          <Switch
            id={id}
            aria-describedby={`${id}-hint`}
            checked={enabled}
            disabled={saving}
            onCheckedChange={save}
          />
        )}
      </div>
      <p id={`${id}-hint`} className="text-xs text-muted-foreground">
        {t("groupAutoReplyHint")}
      </p>
    </div>
  )
}
