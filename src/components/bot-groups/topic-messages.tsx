"use client"

import { useEffect, useRef, type ReactNode } from "react"
import { useTranslations } from "next-intl"
import type { BotGroupMessage } from "@/lib/types"
import type { useBotGroupRunner } from "./use-bot-group-runner"
import type { BotGroupsWorkspace } from "./use-bot-groups-workspace"
import { botMessageAnchor, replayControls } from "./bot-message-actions"
import { BotGroupMessageRow, BotGroupEmptyTopic } from "./bot-group-chat-view"
import { DiscussionLimit, RunOutcome } from "./bot-group-run-panel"

interface TopicMessagesProps {
  empty?: ReactNode
  runner: ReturnType<typeof useBotGroupRunner>
  workspace: BotGroupsWorkspace
  onQuote: (message: BotGroupMessage) => void
}

const PINNED_PX = 64

export function TopicMessages(props: TopicMessagesProps) {
  const { runner, workspace, onQuote } = props
  const t = useTranslations("BotGroups")
  const pane = useRef<HTMLDivElement>(null)
  const pinned = useRef(true)
  const { messages, loading } = runner
  const latest = messages[messages.length - 1]
  const timeline = indexMessages(runner, workspace)
  const { outcomes } = timeline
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
        pinned.current =
          el.scrollHeight - el.scrollTop - el.clientHeight < PINNED_PX
      }}
      className="min-h-0 flex-1 overflow-y-auto py-5"
    >
      {loading && (
        <p role="status" className="text-center text-xs text-muted-foreground">
          {t("loading")}
        </p>
      )}
      {!loading &&
        !messages.length &&
        !runner.error &&
        (props.empty ?? <BotGroupEmptyTopic />)}
      <div
        role="log"
        aria-live="polite"
        className="mx-auto flex w-full max-w-4xl flex-col gap-5 px-4"
      >
        {messages.map((message) => (
          <TopicRow
            key={message.id}
            message={message}
            timeline={timeline}
            runner={runner}
            workspace={workspace}
            onQuote={onQuote}
          />
        ))}
      </div>
    </div>
  )
}

function indexMessages(
  runner: TopicMessagesProps["runner"],
  workspace: BotGroupsWorkspace
) {
  const { messages } = runner
  const bots = new Map(workspace.bots.map((bot) => [bot.id, bot]))
  const roots = new Map(
    messages.flatMap((m) =>
      m.senderKind === "user" && m.runId !== null ? [[m.runId, m] as const] : []
    )
  )
  const outcomes = new Map(
    runner.historyRuns
      .filter((run) => run.state === "failed" || run.state === "stopped")
      .map((run) => [run.rootMessageId, run])
  )
  const limits = new Map(
    runner.historyRuns
      .filter((run) => run.state === "completed" && !!run.failure)
      .map((run) => [run.id, run])
  )
  const lastByRun = new Map(
    messages.flatMap((message) =>
      message.runId === null ? [] : [[message.runId, message.id] as const]
    )
  )
  return { bots, roots, outcomes, limits, lastByRun }
}
type RowProps = TopicMessagesProps & {
  message: BotGroupMessage
  timeline: ReturnType<typeof indexMessages>
}
function TopicRow({ message, runner, workspace, timeline, onQuote }: RowProps) {
  const { bots, roots, outcomes, limits, lastByRun } = timeline
  const outcome = outcomes.get(message.id)
  const original = message.runId === null ? undefined : roots.get(message.runId)
  const limit =
    message.runId !== null && lastByRun.get(message.runId) === message.id
      ? limits.get(message.runId)
      : undefined
  const bot = message.botId == null ? undefined : bots.get(message.botId)
  return (
    <div
      id={botMessageAnchor(message.id)}
      tabIndex={-1}
      className="min-w-0 rounded-md focus:bg-primary/5 focus:outline-2 focus:outline-offset-2 focus:outline-primary"
    >
      <BotGroupMessageRow
        members={workspace.group?.members}
        message={message}
        avatar={bot?.avatar}
        onEditBot={bot ? () => workspace.openDialog("profile", bot) : undefined}
        controls={replayControls(message, original, {
          busy: !runner.ready || runner.sending || !!runner.activeRuns.length,
          send: (id, content) => runner.replay(id, { content }),
          quote: () => onQuote(message),
        })}
      />
      {outcome && <RunOutcome run={outcome} />}
      {limit && <DiscussionLimit run={limit} />}
    </div>
  )
}
