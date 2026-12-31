"use client"

import { useEffect, useState } from "react"
import {
  Check,
  ChevronDown,
  Link2,
  MessageSquareText,
  Plus,
  Settings2,
  Unlink,
  UsersRound,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import { groupMention } from "@/lib/bot-group-mentions"
import type { BotGroup, BotGroupTopic } from "@/lib/types"
import {
  GroupDialogs,
  GroupTopicMessages,
} from "@/components/bot-groups/bot-groups-page"
import { MemberMenu } from "@/components/bot-groups/bot-group-chat-view"
import { BotGroupRunPanel } from "@/components/bot-groups/bot-group-run-panel"
import { BotGroupComposer } from "@/components/bot-groups/bot-group-composer"
import { useBotGroupRunner } from "@/components/bot-groups/use-bot-group-runner"
import type { BotGroupsWorkspace } from "@/components/bot-groups/use-bot-groups-workspace"
import { useLinkedWorkspace } from "./linked-workspace"
import { useGroupLink } from "./group-link"
import { useWorkbenchApps } from "./provider"
import type { GroupAddress } from "./group-drafts"

type Controls = {
  visible: boolean
  quick: boolean
  sent: () => void
  expand: () => void
  retain: (address: GroupAddress, keep: boolean) => void
  entryId: string
}
type TopicProps = {
  workspace: BotGroupsWorkspace
  group: BotGroup
  topic: BotGroupTopic
}

function PickGroup({
  workspace,
  link,
}: {
  workspace: BotGroupsWorkspace
  link: (group: BotGroup) => void
}) {
  const t = useTranslations("WorkbenchApps")
  const { preferences } = useWorkbenchApps()
  const available = workspace.groups.filter(
    (group) => !preferences.groupEntries[group.id] && !group.conversationId
  )
  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-4">
      <h3 className="flex items-center gap-2 text-sm font-medium">
        <UsersRound className="size-4 text-primary" />
        {t("chooseGroup")}
      </h3>
      <p className="mb-5 mt-2 text-xs leading-5 text-muted-foreground">
        {t("groupShortcut")}
      </p>
      <Button
        variant="outline"
        className="mb-2 w-full justify-start rounded-lg"
        disabled={!workspace.ready}
        onClick={() => workspace.openDialog("create")}
      >
        <Plus />
        {t("newGroup")}
      </Button>
      {available.map((group) => (
        <button
          type="button"
          key={group.id}
          className="flex w-full items-center gap-2 rounded-lg p-2.5 text-left text-[13px] hover:bg-accent"
          onClick={() => link(group)}
        >
          <UsersRound className="size-4 shrink-0 text-muted-foreground" />
          <span className="flex-1 truncate">{group.name}</span>
          <span className="flex items-center gap-1.5 text-xs text-primary">
            <Link2 className="size-3.5" />
            {t("link")}
          </span>
        </button>
      ))}
    </div>
  )
}

function GroupOptions({
  workspace,
  group,
}: Pick<TopicProps, "workspace" | "group">) {
  const t = useTranslations("BotGroups")
  const appText = useTranslations("WorkbenchApps")
  const { launch } = useWorkbenchApps()
  const bind = useGroupLink()
  return (
    <>
      <DropdownMenuSeparator />
      <DropdownMenuItem onSelect={() => workspace.createTopic(group)}>
        <Plus />
        {t("newTopic")}
      </DropdownMenuItem>
      <DropdownMenuItem onSelect={() => workspace.openDialog("settings")}>
        <Settings2 />
        {t("groupSettings")}
      </DropdownMenuItem>
      <DropdownMenuItem
        onSelect={() => {
          if (launch) bind(group, launch.entry.id)
        }}
      >
        <Unlink />
        {appText("unlinkGroup")}
      </DropdownMenuItem>
    </>
  )
}

function TopicMenu({ group, topic, workspace }: TopicProps) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          variant="ghost"
          size="sm"
          className="min-w-0 justify-start rounded-lg text-xs"
          title={group.name + " · " + topic.title}
        >
          <MessageSquareText />
          <span className="truncate">{topic.title}</span>
          <ChevronDown className="size-3" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="start"
        className="max-h-[60dvh] w-60 overflow-y-auto"
      >
        <DropdownMenuLabel className="truncate">{group.name}</DropdownMenuLabel>
        {group.topics.map((item) => (
          <DropdownMenuItem
            key={item.id}
            onSelect={() => workspace.open(group, item.id)}
          >
            <span className="flex-1 truncate">{item.title}</span>
            {item.id === topic.id && <Check />}
          </DropdownMenuItem>
        ))}
        <GroupOptions group={group} workspace={workspace} />
      </DropdownMenuContent>
    </DropdownMenu>
  )
}

function useGroupDraft({
  entryId,
  visible,
  topic,
  retain,
  quick,
  sent,
}: TopicProps & Controls) {
  const runner = useBotGroupRunner(visible ? topic.id : null)
  const [ephemeral, setEphemeral] = useState(false)
  const [pending, setPending] = useState(false)
  const keep = ephemeral || pending
  useEffect(() => {
    const address = { entryId, topicId: topic.id }
    retain(address, keep)
    return () => retain(address, false)
  }, [entryId, topic.id, keep, retain])
  const start: typeof runner.start = async (draft) => {
    if (!visible) return false
    setPending(true)
    try {
      const success = await runner.start(draft)
      if (success && quick) sent()
      return success
    } finally {
      setPending(false)
    }
  }
  return { runner: { ...runner, start }, setEphemeral }
}

function LinkedTopic(props: TopicProps & Controls) {
  const { workspace, group, topic, quick, visible, expand } = props
  const { runner, setEphemeral } = useGroupDraft(props)
  const [mention, setMention] = useState<ReturnType<
    typeof groupMention
  > | null>(null)
  return (
    <>
      <div className="flex min-h-11 shrink-0 items-center justify-between gap-1 border-b px-2 text-muted-foreground">
        <TopicMenu {...props} />
        <MemberMenu
          {...props}
          onMention={(name) => setMention(groupMention(name))}
        />
      </div>
      <GroupTopicMessages
        group={group}
        runner={runner}
        workspace={workspace}
        insert={setMention}
      />
      <div className="max-h-[62%] shrink-0 overflow-y-auto pb-2">
        <BotGroupRunPanel
          onExpand={quick ? expand : undefined}
          runs={runner.activeRuns}
          snapshots={runner.snapshots}
          error={runner.error}
          onStop={runner.stop}
          onPermission={runner.respondPermission}
          onQuestion={runner.answerQuestion}
          onConfirmation={runner.respondConfirmation}
        />
        <BotGroupComposer
          topicId={topic.id}
          group={group}
          runner={runner}
          active={visible}
          onEphemeralDraftChange={setEphemeral}
          saving={workspace.saving}
          changeReply={workspace.changeReply}
          mention={mention}
          onConsumed={() => setMention(null)}
        />
      </div>
    </>
  )
}

type LinkedProps = Controls & GroupAddress & { select: (id: number) => void }
export function LinkedGroup({ topicId, select, ...controls }: LinkedProps) {
  const t = useTranslations("BotGroups")
  const { entryId, visible } = controls
  const { workspace, link, group, topic } = useLinkedWorkspace(
    entryId,
    topicId,
    select
  )
  return (
    <section
      aria-label={group?.name ?? t("title")}
      hidden={!visible}
      inert={!visible || undefined}
      className={
        visible
          ? "flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
          : "hidden"
      }
    >
      {workspace.error && (
        <p role="alert" className="px-4 py-2 text-xs text-destructive">
          {workspace.error}
        </p>
      )}
      {workspace.loading ? (
        <p role="status" className="m-auto text-sm text-muted-foreground">
          {t("loading")}
        </p>
      ) : group && topic ? (
        <LinkedTopic
          key={topic.id}
          group={group}
          topic={topic}
          workspace={workspace}
          {...controls}
        />
      ) : group ? (
        <Button className="m-auto" onClick={() => workspace.createTopic(group)}>
          {t("newTopic")}
        </Button>
      ) : (
        <PickGroup workspace={workspace} link={link} />
      )}
      {visible && workspace.dialog && <GroupDialogs workspace={workspace} />}
    </section>
  )
}
