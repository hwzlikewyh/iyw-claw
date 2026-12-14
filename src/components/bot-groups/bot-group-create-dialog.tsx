"use client"

import { useMemo, useState, type FormEvent } from "react"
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
import { BotAvatar } from "./bot-avatar"
import { openFileDialog } from "@/lib/platform"
import { getTransport } from "@/lib/transport"
import { BotProfileDialog } from "./bot-profile-dialog"
import { useAcpAgents } from "@/hooks/use-acp-agents"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import { createBotGroup } from "@/lib/bot-group-api"
import { toErrorMessage } from "@/lib/app-error"
import type {
  BotGroup,
  BotGroupReplyMode,
  BotProfile,
  FolderDetail,
} from "@/lib/types"

const MAX_MEMBERS = 16

interface BotGroupCreateDialogProps {
  onBotSaved: (bot: BotProfile) => void
  open: boolean
  bots: BotProfile[]
  folders: FolderDetail[]
  onOpenChange: (open: boolean) => void
  onCreated: (group: BotGroup) => void
}

export function BotGroupCreateDialog({
  open,
  bots,
  folders,
  onOpenChange,
  onCreated,
  onBotSaved,
}: BotGroupCreateDialogProps) {
  const t = useTranslations("BotGroups")
  const availableBots = useMemo(() => bots.filter((bot) => bot.enabled), [bots])
  const { agents } = useAcpAgents()
  const [addingBot, setAddingBot] = useState(false)
  const [name, setName] = useState("")
  const [chosenFolder, setFolderId] = useState<number | null>(null)
  const [picked, setPicked] = useState("")
  const folderId = picked ? null : (chosenFolder ?? folders[0]?.id ?? null)
  const pickWorkspace = async () => {
    const backend = getTransport()
    try {
      const result = await openFileDialog({
        directory: true,
        multiple: false,
        title: t("addWorkspace"),
      })
      const path = Array.isArray(result) ? result[0] : result
      if (!path || backend !== getTransport()) return
      setPicked(path)
      setError(null)
    } catch (cause) {
      setError(toErrorMessage(cause))
    }
  }
  const [botIds, setBotIds] = useState(() =>
    availableBots.slice(0, 1).map((bot) => bot.id)
  )
  const [replyMode, setReplyMode] = useState<BotGroupReplyMode>("selected")
  const [selectedBotId, setSelectedBotId] = useState<number | null>(
    botIds[0] ?? null
  )
  const [topicTitle, setTopicTitle] = useState(() => t("defaultTopic"))
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const toggleBot = (botId: number) => {
    const next = botIds.includes(botId)
      ? botIds.filter((id) => id !== botId)
      : botIds.length < MAX_MEMBERS
        ? [...botIds, botId]
        : botIds
    setBotIds(next)
    if (selectedBotId === botId && !next.includes(botId)) {
      setSelectedBotId(next[0] ?? null)
    } else if (selectedBotId === null && next.includes(botId)) {
      setSelectedBotId(botId)
    }
  }

  const save = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    if ((!picked && folderId === null) || botIds.length === 0) return
    setSaving(true)
    setError(null)
    try {
      const created = await createBotGroup({
        name,
        folderId,
        folderPath: picked || undefined,
        botIds,
        replyMode,
        selectedBotId: replyMode === "selected" ? selectedBotId : null,
        firstTopicTitle: topicTitle,
      })
      onCreated(created)
      onOpenChange(false)
    } catch (cause) {
      const reason = toErrorMessage(cause)
      setError(
        /folder is unavailable|folder is removed/i.test(reason)
          ? t("invalidFolder")
          : reason
      )
    } finally {
      setSaving(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] min-w-0 overflow-y-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t("newGroup")}</DialogTitle>
        </DialogHeader>
        <form className="space-y-4" onSubmit={save}>
          <div className="grid gap-2">
            <Label htmlFor="group-name">{t("groupName")}</Label>
            <Input
              id="group-name"
              value={name}
              maxLength={80}
              onChange={(event) => setName(event.target.value)}
              required
            />
          </div>
          <div className="grid gap-2">
            <Label htmlFor="group-folder">{t("workingFolder")}</Label>
            {(folders.length > 0 || picked) && (
              <select
                id="group-folder"
                value={picked ? "picked" : (folderId ?? "")}
                onChange={(event) => {
                  setPicked("")
                  setFolderId(Number(event.target.value))
                  setError(null)
                }}
                className="h-9 rounded-md border bg-background px-2 text-sm"
                required
              >
                {picked && <option value="picked">{picked}</option>}
                {folders.map((folder) => (
                  <option key={folder.id} value={folder.id}>
                    {folder.name} · {folder.path}
                  </option>
                ))}
              </select>
            )}
            <Button
              type="button"
              variant="outline"
              disabled={saving}
              onClick={pickWorkspace}
            >
              {t("addWorkspace")}
            </Button>
            <p className="text-xs text-muted-foreground">
              {t("privateWorkspace")}
            </p>
            <p className="text-xs text-muted-foreground">
              {t("workingFolderIsolationHint")}
            </p>
          </div>
          <fieldset className="grid gap-2">
            <legend className="w-full text-sm font-medium">
              <span className="flex items-center justify-between">
                {t("members")}
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  onClick={() => setAddingBot(true)}
                  disabled={saving || botIds.length >= MAX_MEMBERS}
                >
                  {t("newBot")}
                </Button>
              </span>
            </legend>
            <div className="max-h-40 space-y-2 overflow-y-auto rounded-md border p-2">
              {availableBots.map((bot) => (
                <label key={bot.id} className="flex items-center gap-2 text-sm">
                  <input
                    type="checkbox"
                    disabled={
                      botIds.length >= MAX_MEMBERS && !botIds.includes(bot.id)
                    }
                    checked={botIds.includes(bot.id)}
                    onChange={() => toggleBot(bot.id)}
                  />
                  <BotAvatar index={bot.avatar} />
                  <span className="truncate">{bot.name}</span>
                  <span className="ml-auto text-xs text-muted-foreground">
                    {getAgentDisplayName(bot.agentType)}
                  </span>
                </label>
              ))}
              {availableBots.length === 0 ? (
                <p className="text-xs text-muted-foreground">
                  {t("noBotsAvailable")}
                </p>
              ) : null}
            </div>
          </fieldset>
          <div className="grid gap-2">
            <Label htmlFor="group-mode">{t("replyMode")}</Label>
            <select
              id="group-mode"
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
          {replyMode === "selected" && botIds.length > 1 ? (
            <div className="grid gap-2">
              <Label htmlFor="selected-bot">{t("selectedBot")}</Label>
              <select
                id="selected-bot"
                value={selectedBotId ?? ""}
                onChange={(event) =>
                  setSelectedBotId(Number(event.target.value))
                }
                className="h-9 rounded-md border bg-background px-2 text-sm"
              >
                {availableBots
                  .filter((bot) => botIds.includes(bot.id))
                  .map((bot) => (
                    <option key={bot.id} value={bot.id}>
                      {bot.name}
                    </option>
                  ))}
              </select>
            </div>
          ) : null}
          <div className="grid gap-2">
            <Label htmlFor="group-topic">{t("firstTopic")}</Label>
            <Input
              id="group-topic"
              value={topicTitle}
              maxLength={80}
              onChange={(event) => setTopicTitle(event.target.value)}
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
            <Button
              type="submit"
              disabled={
                saving || (!picked && folderId === null) || botIds.length === 0
              }
            >
              {saving ? t("saving") : t("create")}
            </Button>
          </DialogFooter>
        </form>
        {addingBot && (
          <BotProfileDialog
            open
            profile={null}
            agents={agents}
            onOpenChange={setAddingBot}
            onSaved={(bot) => {
              onBotSaved(bot)
              toggleBot(bot.id)
            }}
          />
        )}
      </DialogContent>
    </Dialog>
  )
}
