"use client"

import { useMemo, useState, type FormEvent } from "react"
import { Plus, X } from "lucide-react"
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
import {
  addBotGroupMember,
  removeBotGroupMember,
  updateBotGroup,
} from "@/lib/bot-group-api"
import { toErrorMessage } from "@/lib/app-error"
import { useBotGroups } from "@/contexts/bot-groups-context"
import type { BotGroup, BotGroupReplyMode, BotProfile } from "@/lib/types"

interface BotGroupSettingsDialogProps {
  open: boolean
  group: BotGroup
  bots: BotProfile[]
  onOpenChange: (open: boolean) => void
  onUpdated: (group: BotGroup) => void
}

export function BotGroupSettingsDialog({
  open,
  group,
  bots,
  onOpenChange,
  onUpdated,
}: BotGroupSettingsDialogProps) {
  const t = useTranslations("BotGroups")
  const { requestDelete } = useBotGroups()
  const [name, setName] = useState(group.name)
  const [replyMode, setReplyMode] = useState(group.replyMode)
  const [selectedBotId, setSelectedBotId] = useState(group.selectedBotId)
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const addableBots = useMemo(
    () =>
      bots.filter(
        (bot) =>
          bot.enabled &&
          !group.members.some((member) => member.bot.id === bot.id)
      ),
    [bots, group.members]
  )

  const [addBotId, setAddBotId] = useState<number | null>(
    addableBots[0]?.id ?? null
  )

  const save = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    setSaving(true)
    setError(null)
    try {
      const updated = await updateBotGroup({
        id: group.id,
        name,
        replyMode,
        selectedBotId: replyMode === "selected" ? selectedBotId : null,
      })
      onUpdated(updated)
      onOpenChange(false)
    } catch (cause) {
      setError(toErrorMessage(cause))
    } finally {
      setSaving(false)
    }
  }

  const changeMember = async (botId: number, add: boolean) => {
    if (saving) return
    setSaving(true)
    setError(null)
    try {
      const updated = add
        ? await addBotGroupMember(group.id, botId)
        : await removeBotGroupMember(group.id, botId)
      onUpdated(updated)
      setSelectedBotId(updated.selectedBotId)
      setAddBotId(
        bots.find(
          (bot) =>
            bot.enabled &&
            !updated.members.some((member) => member.bot.id === bot.id)
        )?.id ?? null
      )
    } catch (cause) {
      setError(toErrorMessage(cause))
    } finally {
      setSaving(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] min-w-0 overflow-y-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t("groupSettings")}</DialogTitle>
        </DialogHeader>
        <form className="space-y-4" onSubmit={save}>
          <div className="grid gap-2">
            <Label htmlFor="settings-group-name">{t("groupName")}</Label>
            <Input
              id="settings-group-name"
              value={name}
              maxLength={80}
              onChange={(event) => setName(event.target.value)}
              required
            />
          </div>
          <div className="grid gap-2">
            <Label htmlFor="settings-reply-mode">{t("replyMode")}</Label>
            <select
              id="settings-reply-mode"
              value={replyMode}
              onChange={(event) =>
                setReplyMode(event.target.value as BotGroupReplyMode)
              }
              className="h-9 rounded-md border bg-background px-2 text-sm"
            >
              <option value="selected">{t("replyModes.selected")}</option>
              <option value="all">{t("replyModes.all")}</option>
              <option value="mention">{t("replyModes.mention")}</option>
            </select>
          </div>
          {replyMode === "selected" ? (
            <div className="grid gap-2">
              <Label htmlFor="settings-selected-bot">{t("selectedBot")}</Label>
              <select
                id="settings-selected-bot"
                value={selectedBotId ?? ""}
                onChange={(event) =>
                  setSelectedBotId(Number(event.target.value))
                }
                className="h-9 rounded-md border bg-background px-2 text-sm"
              >
                {group.members.map((member) => (
                  <option
                    key={member.bot.id}
                    disabled={!member.bot.enabled}
                    value={member.bot.id}
                  >
                    {member.bot.name}
                  </option>
                ))}
              </select>
            </div>
          ) : null}
          <fieldset className="grid gap-2">
            <legend className="text-sm font-medium">{t("members")}</legend>
            <div className="space-y-1 rounded-md border p-2">
              {group.members.map((member) => (
                <div
                  key={member.bot.id}
                  className="flex min-h-9 items-center justify-between gap-3"
                >
                  <div className="min-w-0">
                    <p className="truncate text-sm font-medium">
                      {member.bot.name}
                    </p>
                    <p className="truncate text-xs text-muted-foreground">
                      {member.bot.description}
                    </p>
                    {member.workspace && (
                      <p
                        className="mt-1 truncate text-xs text-muted-foreground"
                        title={member.workspace.path}
                      >
                        {member.workspace.branch && (
                          <span>{member.workspace.branch} · </span>
                        )}
                        {member.workspace.path}
                      </p>
                    )}
                  </div>
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon-sm"
                    disabled={saving || group.members.length <= 1}
                    title={t("removeMember")}
                    aria-label={t("removeMember")}
                    onClick={() => void changeMember(member.bot.id, false)}
                  >
                    <X className="size-3.5" />
                  </Button>
                </div>
              ))}
            </div>
            {addableBots.length > 0 ? (
              <div className="flex gap-2">
                <select
                  aria-label={t("addMember")}
                  value={addBotId ?? ""}
                  onChange={(event) => setAddBotId(Number(event.target.value))}
                  className="h-9 min-w-0 flex-1 rounded-md border bg-background px-2 text-sm"
                >
                  {addableBots.map((bot) => (
                    <option key={bot.id} value={bot.id}>
                      {bot.name}
                    </option>
                  ))}
                </select>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={saving || addBotId === null}
                  onClick={() =>
                    addBotId !== null && void changeMember(addBotId, true)
                  }
                >
                  <Plus className="size-3.5" />
                  {t("addMember")}
                </Button>
              </div>
            ) : null}
          </fieldset>
          {error ? (
            <p role="alert" className="text-sm text-destructive">
              {error}
            </p>
          ) : null}
          <DialogFooter>
            <Button
              type="button"
              variant="ghost"
              disabled={saving}
              className="text-destructive sm:mr-auto"
              onClick={() =>
                requestDelete({ kind: "group", id: group.id, name: group.name })
              }
            >
              {t("deleteGroup")}
            </Button>
            <Button
              type="button"
              variant="outline"
              onClick={() => onOpenChange(false)}
            >
              {t("cancel")}
            </Button>
            <Button type="submit" disabled={saving}>
              {saving ? t("saving") : t("save")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
