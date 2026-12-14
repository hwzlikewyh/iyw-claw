"use client"

import { useEffect, useState } from "react"
import {
  AtSign,
  Bot,
  Check,
  Loader2,
  Plus,
  UserRoundPlus,
  X,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { AgentIcon } from "@/components/agent-icon"
import { Button } from "@/components/ui/button"
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogDescription,
  DialogTitle,
} from "@/components/ui/dialog"
import { Input } from "@/components/ui/input"
import { useAcpAgents } from "@/hooks/use-acp-agents"
import { listBotProfiles } from "@/lib/bot-group-api"
import { toErrorMessage } from "@/lib/app-error"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import type { BotProfile } from "@/lib/types"
import type { ConversationParticipants } from "./conversation-bots-context"
import { BotProfileDialog } from "./bot-profile-dialog"

type DialogProps = { participants: ConversationParticipants }

export function ConversationBotButton({ participants }: DialogProps) {
  const t = useTranslations("BotGroups")
  const members = participants.group?.members ?? []
  return (
    <Button
      variant="ghost"
      size="sm"
      type="button"
      className="h-7 gap-1.5 px-2 text-xs text-muted-foreground"
      title={t("invite")}
      aria-label={t("invite")}
      disabled={participants.saving}
      onClick={() => participants.setOpen(true)}
    >
      {members.length ? (
        <Bot className="size-4" />
      ) : (
        <UserRoundPlus className="size-4" />
      )}
      {members.length
        ? t("participants", { count: members.length })
        : t("invite")}
    </Button>
  )
}

export function ConversationBotDialog({ participants }: DialogProps) {
  const t = useTranslations("BotGroups")
  const { agents } = useAcpAgents()
  const [creating, setCreating] = useState(false)
  const [profiles, setProfiles] = useState<BotProfile[] | null>(null)
  const [search, setSearch] = useState("")
  const [error, setError] = useState<string | null>(null)
  const [attempt, reload] = useState(0)
  useEffect(() => {
    let closed = false
    void listBotProfiles()
      .then((items) => {
        if (!closed) {
          setProfiles(items)
          setError(null)
        }
      })
      .catch((cause) => {
        if (!closed) setError(toErrorMessage(cause))
      })
    return () => {
      closed = true
    }
  }, [attempt])
  return (
    <Dialog
      open
      onOpenChange={(next) => {
        if (!participants.saving) participants.setOpen(next)
      }}
    >
      <DialogContent className="max-h-[85dvh] min-w-0 gap-3 overflow-auto sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{t("invite")}</DialogTitle>
          <DialogDescription>{t("inviteHint")}</DialogDescription>
        </DialogHeader>
        <Input
          placeholder={t("searchBots")}
          aria-label={t("searchBots")}
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
        {error || participants.error ? (
          <div role="alert" className="text-sm text-destructive">
            {error ?? participants.error}
            <Button
              variant="link"
              onClick={() => {
                reload((n) => n + 1)
                void participants.reload()
              }}
            >
              {t("retryGroups")}
            </Button>
          </div>
        ) : !profiles || participants.loading ? (
          <Loader2
            className="mx-auto my-3 size-4 animate-spin"
            aria-label={t("loading")}
          />
        ) : (
          <BotList
            participants={participants}
            profiles={profiles}
            search={search}
          />
        )}
        <Button
          type="button"
          variant="outline"
          disabled={participants.saving}
          onClick={() => setCreating(true)}
        >
          <Plus className="size-4" />
          {t("newBot")}
        </Button>
        {creating && (
          <BotProfileDialog
            open
            profile={null}
            agents={agents}
            onOpenChange={setCreating}
            onSaved={(bot) => {
              setProfiles((prev) => [bot, ...(prev ?? [])])
              setSearch("")
            }}
          />
        )}
      </DialogContent>
    </Dialog>
  )
}

function BotList({
  participants,
  profiles,
  search,
}: DialogProps & { profiles: BotProfile[]; search: string }) {
  const t = useTranslations("BotGroups")
  const attached = new Set(participants.group?.members.map(({ bot }) => bot.id))
  const candidates = profiles
    .filter((bot) =>
      [bot.name, bot.description, getAgentDisplayName(bot.agentType)].some(
        (value) => value.toLowerCase().includes(search.trim().toLowerCase())
      )
    )
    .sort((a, b) => Number(attached.has(b.id)) - Number(attached.has(a.id)))
  if (!candidates.length)
    return (
      <p className="py-4 text-center text-sm text-muted-foreground">
        {t(profiles.length ? "noBotMatches" : "noBotsAvailable")}
      </p>
    )
  return (
    <ul className="max-h-[45dvh] min-h-0 space-y-1 overflow-y-auto">
      {candidates.map((bot) => (
        <BotRow
          key={bot.id}
          bot={bot}
          joined={attached.has(bot.id)}
          participants={participants}
        />
      ))}
    </ul>
  )
}

function BotRow({
  participants,
  bot,
  joined,
}: DialogProps & { bot: BotProfile; joined: boolean }) {
  const t = useTranslations("BotGroups")
  const agent = getAgentDisplayName(bot.agentType)
  const disabled = participants.saving || !bot.enabled
  return (
    <li className="flex items-center gap-3 rounded-lg px-2 py-2 hover:bg-muted/60">
      <span className="grid size-9 shrink-0 place-items-center rounded-full border bg-background">
        <AgentIcon agentType={bot.agentType} className="size-5" />
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5">
          <span className="truncate text-sm font-medium" title={bot.name}>
            {bot.name}
          </span>
          {joined && (
            <Check
              className="size-3.5 shrink-0 text-primary"
              aria-label={t("joined")}
            />
          )}
        </div>
        <p className="truncate text-xs text-muted-foreground">
          {agent}
          {bot.description && ` · ${bot.description}`}
        </p>
      </div>
      {joined ? (
        <div className="flex gap-1">
          <Button
            variant="ghost"
            size="sm"
            disabled={disabled}
            onClick={() => participants.address(bot)}
          >
            <AtSign className="size-3.5" />
            {t("mentionMember")}
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            title={t("removeMember")}
            aria-label={t("removeBotNamed", { name: bot.name })}
            disabled={participants.saving}
            onClick={() => void participants.change(bot, true)}
          >
            <X className="size-4" />
          </Button>
        </div>
      ) : (
        <Button
          size="sm"
          variant="outline"
          disabled={disabled}
          aria-label={t("joinBotNamed", { name: bot.name })}
          onClick={() => void participants.change(bot, false)}
        >
          {t(bot.enabled ? "join" : "agentUnavailable")}
        </Button>
      )}
    </li>
  )
}
