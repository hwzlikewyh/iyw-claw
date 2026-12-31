"use client"

import { useMemo, useState } from "react"
import { FolderGit2, Settings2 } from "lucide-react"
import { useTranslations } from "next-intl"
import { ChatInput } from "@/components/chat/chat-input"
import { GroupComposerContext } from "@/components/chat/composer/group-composer-context"
import { AgentIcon } from "@/components/agent-icon"
import { RoundSelector } from "./bot-round-selector"
import { BotGroupReplyPicker } from "./bot-group-reply-picker"
import type { SuggestionGroup } from "@/components/chat/composer/suggestion/types"
import type { ComposerInjectContent } from "@/components/chat/message-input"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import {
  composerBot,
  enabledGroupBots,
  previewMentions,
} from "@/lib/bot-group-mentions"
import type {
  BotGroup,
  BotProfile,
  PromptDraft,
  PromptInputBlock,
} from "@/lib/types"
import type { BotGroupsWorkspace } from "./use-bot-groups-workspace"
import type { useBotGroupRunner } from "./use-bot-group-runner"
import { memberPreferences, useBotAgentOptions } from "./bot-group-run-prompt"
import { botSuggestion } from "./bot-mention-suggestions"

interface ComposerProps {
  active?: boolean
  onEphemeralDraftChange?: (pending: boolean) => void
  group: BotGroup
  topicId: number
  runner: ReturnType<typeof useBotGroupRunner>
  saving: boolean
  changeReply: BotGroupsWorkspace["changeReply"]
  mention: ComposerInjectContent | null
  onConsumed: () => void
}

const capabilities = { image: true, audio: false, embedded_context: true }

export function useGroupMentions(group: BotGroup | null) {
  const t = useTranslations("BotGroups")
  return useMemo<SuggestionGroup>(
    () => ({
      kind: "agent",
      label: t("members"),
      items: [
        ...(group ? enabledGroupBots(group) : []).map(botSuggestion),
        {
          reference: {
            refType: "agent",
            id: "group-all",
            label: t("everyone"),
            uri: null,
            meta: null,
          },
          keywords: "everyone 所有人",
          detail: t("replyModes.all"),
        },
      ],
    }),
    [group, t]
  )
}

export function BotGroupComposer(props: ComposerProps) {
  const t = useTranslations("BotGroups")
  const [editingId, setEditingId] = useState<number | null>(null)
  const [ids, setIds] = useState<number[]>([])
  const [rounds, setRounds] = useState<number | undefined>()
  const members = useGroupMentions(props.group)
  const { group } = props
  const scope = useMemo(
    () => ({
      members,
      onDraftChange: (text: string) => {
        const next = previewMentions(text, enabledGroupBots(group))
        setIds((current) => (current.join() === next.join() ? current : next))
      },
    }),
    [group, members]
  )
  const mentions = enabledGroupBots(group).filter((item) =>
    ids.includes(item.id)
  )
  const bot = composerBot(group, editingId, mentions)
  const active = !!props.runner.activeRuns.length
  const participants =
    mentions.length ||
    (group.replyMode === "all" ? enabledGroupBots(group).length : 0)
  if (!bot)
    return (
      <p role="status" className="px-4 py-3 text-sm text-muted-foreground">
        {t("noEnabledMembers")}
      </p>
    )
  return (
    <>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-1 px-5 pt-2 pb-1.5 text-xs text-muted-foreground">
        <BotGroupReplyPicker
          group={group}
          mentions={mentions}
          changeReply={props.changeReply}
          disabled={props.saving || !!props.runner.activeRuns.length}
        />
        {(
          mentions.length ? mentions.length > 1 : group.replyMode !== "selected"
        ) ? (
          <label className="flex min-w-0 items-center gap-1.5">
            <Settings2 className="size-3.5 shrink-0" aria-hidden />
            <select
              className="max-w-52 truncate bg-background"
              aria-label={t("settingsFor")}
              value={bot.id}
              onChange={(event) => setEditingId(Number(event.target.value))}
            >
              {(mentions.length ? mentions : enabledGroupBots(group)).map(
                (item) => (
                  <option key={item.id} value={item.id}>
                    {item.name} · {getAgentDisplayName(item.agentType)}
                  </option>
                )
              )}
            </select>
          </label>
        ) : (
          <span className="flex items-center gap-1.5">
            <AgentIcon className="size-3.5" agentType={bot.agentType} />
            {getAgentDisplayName(bot.agentType)}
          </span>
        )}
        <RoundSelector
          count={participants}
          value={rounds}
          onChange={setRounds}
          disabled={props.saving || active || props.runner.sending}
        />
      </div>
      <GroupComposerContext.Provider value={scope}>
        <MemberInput
          {...props}
          bot={bot}
          rounds={rounds}
          onSent={() => setRounds(undefined)}
        />
      </GroupComposerContext.Provider>
      <GroupWorkspaceLabel group={props.group} bot={bot} />
    </>
  )
}

function GroupWorkspaceLabel({
  group,
  bot,
}: {
  group: BotGroup
  bot: BotProfile
}) {
  const t = useTranslations("BotGroups")
  const member = group.members.find((item) => item.bot.id === bot.id)
  const workspace = group.replyMode === "selected" ? member?.workspace : null
  const path = workspace?.path ?? group.folderPath
  const name = path.split(/[\\/]/).filter(Boolean).pop() || path
  return (
    <div
      className="flex min-w-0 items-center gap-1.5 px-6 pt-1 text-xs text-muted-foreground"
      title={path}
    >
      <FolderGit2 className="size-3.5 shrink-0" aria-hidden />
      <span className="truncate">{name}</span>
      {workspace?.branch && (
        <span className="truncate">· {workspace.branch}</span>
      )}
      <span className="shrink-0">· {t("isolatedWorkspaces")}</span>
    </div>
  )
}

function collectAttachments(blocks: PromptInputBlock[]) {
  return blocks.flatMap<PromptInputBlock>((block) => {
    if (block.type === "text") return []
    if (block.type === "image" && block.data) {
      return [{ type: "image", data: block.data, mime_type: block.mime_type }]
    }
    return [block]
  })
}

export function useReadBotDraft(onError: (message: string) => void) {
  const t = useTranslations("BotGroups")
  return (draft: PromptDraft) => {
    const attachments = collectAttachments(draft.blocks)
    if (
      draft.skillPackage ||
      attachments.some(
        (block) =>
          block.type === "resource_link" ||
          (block.type === "image" && !block.data) ||
          (block.type === "resource" && !block.text && !block.blob)
      )
    ) {
      onError(t("unsupportedReference"))
      return false
    }
    const text = draft.blocks
      .filter((block) => block.type === "text")
      .map((block) => block.text)
      .join("\n")
      .trim()
    const content =
      text || (attachments.length ? t("attachments") : draft.displayText.trim())
    if (!content) return false
    return { content, attachments }
  }
}

export function useBotSubmission({
  group,
  runner,
  bot,
  topicId,
}: {
  topicId: number | null
  group: BotGroup | null
  runner: ReturnType<typeof useBotGroupRunner>
  bot: BotProfile | null
}) {
  const readDraft = useReadBotDraft(runner.setError)
  return function submit(
    draft: PromptDraft,
    mode?: string | null,
    selection?: { recipients?: number[]; rounds?: number }
  ) {
    if (!group || !topicId || !bot || !runner.ready || runner.activeRuns.length)
      return false
    const payload = readDraft(draft)
    if (!payload) return false
    const { content, attachments } = payload
    const preferences = enabledGroupBots(group)
      .filter(
        (item) =>
          !selection?.recipients || selection.recipients.includes(item.id)
      )
      .map((item) => memberPreferences(item, topicId))
    const current = preferences.find((item) => item.botId === bot.id)
    if (mode && current) current.modeId = mode
    return runner.start({
      content,
      rounds: selection?.rounds,
      preferences,
      attachments,
      conversationId: group.conversationId ?? undefined,
    })
  }
}

function MemberInput(
  props: ComposerProps & {
    bot: BotProfile
    rounds?: number
    onSent: () => void
  }
) {
  const { bot, group, runner, topicId, rounds, active: visible = true } = props
  const t = useTranslations("BotGroups")
  const options = useBotAgentOptions(bot, topicId)
  const active = runner.activeRuns[0]
  const blocked = !visible || props.saving || !runner.ready
  const submit = useBotSubmission({ group, runner, bot, topicId })
  const send = async (draft: PromptDraft, mode?: string | null) => {
    if (blocked || active) return false
    const sent = await submit(draft, mode, { rounds })
    if (sent) props.onSent()
    return sent
  }
  return (
    <ChatInput
      {...options}
      isActive={visible}
      allowOfflineCompose={visible}
      onEphemeralDraftChange={props.onEphemeralDraftChange}
      status={active ? "prompting" : blocked ? null : "connected"}
      blockOfflineSend={blocked}
      onSend={send}
      onCancel={() => {
        if (active) void runner.stop(active.id)
      }}
      promptCapabilities={capabilities}
      agentType={bot.agentType}
      agentName={getAgentDisplayName(bot.agentType)}
      draftStorageKey={`bot-group-topic:${topicId}`}
      injectContent={props.mention}
      onInjectConsumed={props.onConsumed}
      placeholder={t("messagePlaceholder")}
    />
  )
}
