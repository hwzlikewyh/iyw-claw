"use client"

import { useEffect, useRef, useState } from "react"
import { Bot, Plus, UsersRound } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { useAcpAgents } from "@/hooks/use-acp-agents"
import { groupMention } from "@/lib/bot-group-mentions"
import type { BotGroup, BotGroupTopic } from "@/lib/types"
import { BotGroupCreateDialog } from "./bot-group-create-dialog"
import {
  BotGroupHeader,
  BotGroupMessageRow,
  BotGroupEmptyTopic,
} from "./bot-group-chat-view"
import { BotGroupComposer } from "./bot-group-composer"
import { BotGroupRunPanel, RunOutcome } from "./bot-group-run-panel"
import { BotGroupSettingsDialog } from "./bot-group-settings-dialog"
import { BotGroupTopicDialog } from "./bot-group-topic-dialog"
import { BotProfileDialog } from "./bot-profile-dialog"
import { useBotGroupRunner } from "./use-bot-group-runner"
import {
  useBotGroupsWorkspace,
  type BotGroupsWorkspace,
} from "./use-bot-groups-workspace"

export function BotGroupsPage() {
  const workspace = useBotGroupsWorkspace()
  const { group, topic, error, loading } = workspace
  const t = useTranslations("BotGroups")
  return (
    <section
      aria-label={t("title")}
      className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden bg-background"
    >
      {error && (
        <p role="alert" className="shrink-0 px-4 py-2 text-sm text-destructive">
          {error}
        </p>
      )}
      {loading ? (
        <div role="status" className="m-auto text-sm text-muted-foreground">
          {t("loading")}
        </div>
      ) : group && topic ? (
        <Topic
          key={topic.id}
          workspace={workspace}
          group={group}
          topic={topic}
        />
      ) : (
        <EmptyGroups workspace={workspace} />
      )}
      {workspace.dialog && <GroupDialogs workspace={workspace} />}
    </section>
  )
}

interface TopicProps {
  workspace: BotGroupsWorkspace
  group: BotGroup
  topic: BotGroupTopic
}

function Topic({ workspace, group, topic }: TopicProps) {
  const t = useTranslations("BotGroups")
  const runner = useBotGroupRunner(topic.id)
  const [mention, setMention] = useState<{
    text: string
    append: boolean
  } | null>(null)
  return (
    <>
      <BotGroupHeader
        messages={runner.messages}
        group={group}
        topic={topic}
        workspace={workspace}
        onMention={(name) => setMention(groupMention(name))}
      />
      <TopicMessages runner={runner} workspace={workspace} />
      <div className="mx-auto w-full max-w-4xl shrink-0 pb-2">
        <BotGroupRunPanel
          runs={runner.activeRuns}
          snapshots={runner.snapshots}
          error={
            runner.error &&
            /(?:group folder|workspace root) is unavailable/i.test(runner.error)
              ? t("restoreFolder", { path: group.folderPath })
              : runner.error
          }
          onStop={runner.stop}
          onPermission={runner.respondPermission}
          onQuestion={runner.answerQuestion}
          onConfirmation={runner.respondConfirmation}
        />
        <BotGroupComposer
          group={group}
          topicId={topic.id}
          runner={runner}
          saving={workspace.saving}
          changeReply={workspace.changeReply}
          mention={mention}
          onConsumed={() => setMention(null)}
        />
      </div>
    </>
  )
}

interface TopicMessagesProps {
  runner: ReturnType<typeof useBotGroupRunner>
  workspace: BotGroupsWorkspace
}

function TopicMessages({ runner, workspace }: TopicMessagesProps) {
  const t = useTranslations("BotGroups")
  const pane = useRef<HTMLDivElement>(null)
  const pinned = useRef(true)
  const { messages, loading } = runner
  const latest = messages[messages.length - 1]
  const outcomes = new Map(
    runner.historyRuns
      .filter((run) => run.state === "failed" || run.state === "stopped")
      .map((run) => [run.rootMessageId, run])
  )
  const latestOutcome = latest && outcomes.get(latest.id)
  useEffect(() => {
    const el = pane.current
    if (el && (pinned.current || latest?.senderKind === "user"))
      el.scrollTop = el.scrollHeight
  }, [latest?.id, latest?.senderKind, latestOutcome?.id])
  return (
    <div
      ref={pane}
      onScroll={({ currentTarget: el }) => {
        pinned.current = el.scrollHeight - el.scrollTop - el.clientHeight < 64
      }}
      className="min-h-0 flex-1 overflow-y-auto py-5"
    >
      {loading && (
        <p role="status" className="text-center text-xs text-muted-foreground">
          {t("loading")}
        </p>
      )}
      {!loading && !messages.length && !runner.error && <BotGroupEmptyTopic />}
      <div
        role="log"
        aria-live="polite"
        className="mx-auto flex w-full max-w-4xl flex-col gap-5 px-4"
      >
        {messages.map((message) => {
          const outcome = outcomes.get(message.id)
          return (
            <div
              id={`topic-message-${message.id}`}
              tabIndex={-1}
              key={message.id}
              className="min-w-0 rounded-md focus:bg-primary/5 focus:outline-2 focus:outline-offset-2 focus:outline-primary"
            >
              <BotGroupMessageRow
                members={workspace.group?.members}
                message={message}
                avatar={
                  workspace.bots.find((item) => item.id === message.botId)
                    ?.avatar
                }
                onEditBot={(id) => {
                  const bot = workspace.bots.find((item) => item.id === id)
                  if (bot) workspace.openDialog("profile", bot)
                }}
              />
              {outcome && <RunOutcome run={outcome} />}
            </div>
          )
        })}
      </div>
    </div>
  )
}

function GroupDialogs({ workspace }: { workspace: BotGroupsWorkspace }) {
  const { agents } = useAcpAgents()
  const { dialog, group, setDialog, ready, bots } = workspace
  const close = (open: boolean) => {
    if (!open) setDialog(null)
  }
  if (dialog === "profile")
    return (
      <BotProfileDialog
        open
        profile={workspace.editingBot}
        agents={agents}
        onOpenChange={close}
        onSaved={workspace.handleBotSaved}
      />
    )
  if (dialog === "topic" && group)
    return (
      <BotGroupTopicDialog
        open
        groupId={group.id}
        onOpenChange={close}
        onCreated={workspace.handleTopicCreated}
      />
    )
  if (!ready) return null
  if (dialog === "create")
    return (
      <BotGroupCreateDialog
        open
        bots={bots}
        folders={workspace.folders}
        onOpenChange={close}
        onBotSaved={workspace.handleBotSaved}
        onCreated={workspace.handleGroupCreated}
      />
    )
  if (dialog === "settings" && group)
    return (
      <BotGroupSettingsDialog
        open
        group={group}
        bots={bots}
        onOpenChange={close}
        onUpdated={workspace.updateGroup}
      />
    )
  return null
}

function EmptyGroups({ workspace }: { workspace: BotGroupsWorkspace }) {
  const t = useTranslations("BotGroups")
  return (
    <div className="m-auto flex max-w-sm flex-col items-center gap-3 px-6 text-center">
      <UsersRound className="size-8 text-muted-foreground" aria-hidden />
      <h1 className="font-medium">{t("title")}</h1>
      <p className="text-sm text-muted-foreground">{t("emptyHint")}</p>
      <div className="flex flex-wrap justify-center gap-2">
        <Button
          variant="outline"
          onClick={() => workspace.openDialog("profile")}
        >
          <Bot className="size-4" />
          {t("newBot")}
        </Button>
        <Button onClick={() => workspace.openDialog("create")}>
          <Plus className="size-4" />
          {t("newGroup")}
        </Button>
      </div>
    </div>
  )
}
