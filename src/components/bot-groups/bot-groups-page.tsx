"use client"

import { useState } from "react"
import { Bot, Plus, UsersRound } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { useAcpAgents } from "@/hooks/use-acp-agents"
import { groupMention } from "@/lib/bot-group-mentions"
import type { BotGroup, BotGroupTopic } from "@/lib/types"
import { quoteBotMessage } from "./bot-message-actions"
import { BotGroupCreateDialog } from "./bot-group-create-dialog"
import { BotGroupHeader } from "./bot-group-chat-view"
import { TopicMessages } from "./topic-messages"
import {
  GroupShortcuts,
  GroupWelcome,
} from "@/components/workbench/apps/group-shortcuts"
import { BotGroupComposer } from "./bot-group-composer"
import { BotGroupRunPanel } from "./bot-group-run-panel"
import { BotGroupSettingsDialog } from "./bot-group-settings-dialog"
import { BotGroupTopicDialog } from "./bot-group-topic-dialog"
import { BotProfileDialog } from "./bot-profile-dialog"
import { BotManagementDialog } from "./bot-management-dialog"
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
      <GroupTopicMessages
        group={group}
        runner={runner}
        workspace={workspace}
        insert={setMention}
      />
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
        <GroupShortcuts group={group} insert={setMention} />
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

export function GroupTopicMessages({
  runner,
  workspace,
  group,
  insert,
}: Pick<TopicProps, "workspace" | "group"> & {
  runner: ReturnType<typeof useBotGroupRunner>
  insert: (content: ReturnType<typeof groupMention>) => void
}) {
  const t = useTranslations("BotGroups")
  return (
    <TopicMessages
      empty={<GroupWelcome group={group} insert={insert} />}
      runner={runner}
      workspace={workspace}
      onQuote={(message) =>
        insert({
          text: quoteBotMessage(
            message,
            message.botName ??
              t(
                message.senderKind === "user"
                  ? "you"
                  : message.senderKind === "bot"
                    ? "bot"
                    : "system"
              )
          ),
          append: true,
        })
      }
    />
  )
}

export function GroupDialogs({ workspace }: { workspace: BotGroupsWorkspace }) {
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
  if (dialog === "manageBots")
    return <BotManagementDialog workspace={workspace} />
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
  const group = workspace.group
  return (
    <div className="m-auto flex max-w-sm flex-col items-center gap-3 px-6 text-center">
      <UsersRound className="size-8 text-muted-foreground" aria-hidden />
      <h1 className="font-medium">{group?.name ?? t("title")}</h1>
      <p className="text-sm text-muted-foreground">
        {t(group ? "noTopics" : "emptyHint")}
      </p>
      <div className="flex flex-wrap justify-center gap-2">
        <Button
          variant="outline"
          onClick={() => workspace.openDialog("manageBots")}
        >
          <Bot className="size-4" />
          {t("manageBots")}
        </Button>
        <Button
          onClick={() =>
            group
              ? workspace.createTopic(group)
              : workspace.openDialog("create")
          }
        >
          <Plus className="size-4" />
          {t(group ? "newTopic" : "newGroup")}
        </Button>
      </div>
    </div>
  )
}
