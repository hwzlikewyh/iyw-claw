"use client"

import { StopCircle } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { TaskLine } from "@/components/workbench/apps/task-line"
import { useProjectChat } from "@/components/workbench/apps/project-chat"
import {
  classifyAgentRuntimeError,
  sanitizeAgentRuntimeErrorDetails,
} from "@/lib/agent-runtime-error"
import { reportedRequestCause } from "@/lib/request-host-diagnostics"
import { BotGroupPendingInteraction } from "./bot-group-pending-interaction"
import type {
  BotGroupRun,
  BotGroupRunStep,
  LiveSessionSnapshot,
  QuestionAnswer,
} from "@/lib/types"

interface BotGroupRunPanelProps {
  onExpand?: () => void
  readOnly?: boolean
  runs: BotGroupRun[]
  snapshots: Record<number, LiveSessionSnapshot>
  error: string | null
  onStop: (runId: number) => Promise<void>
  onPermission: (
    runId: number,
    stepId: number,
    requestId: string,
    optionId: string
  ) => Promise<void>
  onQuestion: (
    runId: number,
    stepId: number,
    questionId: string,
    answer: QuestionAnswer
  ) => Promise<void>
  onConfirmation: (
    runId: number,
    stepId: number,
    confirmationId: string,
    confirmed: boolean
  ) => Promise<void>
}

type RunDetails = { run: BotGroupRun; panel: BotGroupRunPanelProps }

function RunSteps({ run, panel }: RunDetails) {
  const t = useTranslations("BotGroups")
  return (
    <>
      <span className="text-xs font-medium">
        {run.rounds && run.membersPerRound
          ? t("roundProgress", {
              current: Math.min(
                run.rounds,
                Math.ceil(run.steps.length / run.membersPerRound)
              ),
              total: run.rounds,
            })
          : t("runInProgress")}
      </span>
      {run.steps
        .filter(
          (step) => step.status !== "completed" && step.status !== "stopped"
        )
        .map((step) => (
          <StepStatus
            key={step.id}
            step={step}
            snapshot={panel.snapshots[step.id]}
          />
        ))}
    </>
  )
}

function RunHeader({
  run,
  panel,
  expand,
}: RunDetails & { expand?: () => void }) {
  const t = useTranslations("BotGroups")
  const stop = () => void panel.onStop(run.id)
  if (expand)
    return (
      <TaskLine
        activity={run.state}
        expand={expand}
        stop={panel.readOnly ? undefined : stop}
      />
    )
  return (
    <div className="flex items-center justify-between gap-3 px-3 py-2">
      <div className="flex min-w-0 flex-wrap items-center gap-x-3 gap-y-1">
        <RunSteps run={run} panel={panel} />
      </div>
      <Button
        disabled={panel.readOnly}
        type="button"
        variant="ghost"
        size="icon-sm"
        title={t("stopRun")}
        aria-label={t("stopRun")}
        onClick={stop}
      >
        <StopCircle className="size-4" />
      </Button>
    </div>
  )
}

export function BotGroupRunPanel(props: BotGroupRunPanelProps) {
  const project = useProjectChat()
  const expand = props.onExpand ?? (project?.quick ? project.expand : undefined)
  if (props.runs.length === 0 && !props.error) return null
  return (
    <section
      className={
        expand
          ? "max-h-[32dvh] shrink-0 overflow-y-auto"
          : "mx-4 max-h-[32dvh] shrink-0 overflow-y-auto rounded-lg border border-border bg-muted/15"
      }
    >
      {props.error ? (
        <p role="alert" className="px-3 py-2 text-sm text-destructive">
          {props.error}
        </p>
      ) : null}
      {props.runs.map((run) => (
        <div key={run.id} className="border-b border-border last:border-b-0">
          <RunHeader run={run} panel={props} expand={expand} />
          {run.steps.map((step) => {
            const snapshot = props.snapshots[step.id]
            return snapshot && !props.readOnly ? (
              <BotGroupPendingInteraction
                key={`${run.id}-${step.id}`}
                runId={run.id}
                step={step}
                snapshot={snapshot}
                onPermission={props.onPermission}
                onQuestion={props.onQuestion}
                onConfirmation={props.onConfirmation}
              />
            ) : null
          })}
        </div>
      ))}
    </section>
  )
}

function MemberError({ message }: { message: string | null }) {
  const t = useTranslations("BotGroups")
  const runtime = useTranslations("Folder.chat.acpConnections.backendErrors")
  const reported = useTranslations(
    "Folder.chat.acpConnections.modelNetwork.host.reported"
  )
  if (!message) return t("unknownFailure")
  if (message === "Bot task timed out") return t("runTimeout")
  const cause = reportedRequestCause(message)
  if (cause) return reported(cause)
  const category = classifyAgentRuntimeError(message)
  if (category) return runtime(category)
  return sanitizeAgentRuntimeErrorDetails(message) || runtime("requestFailed")
}

export function RunOutcome({ run }: { run: BotGroupRun }) {
  const t = useTranslations("BotGroups")
  const failed = run.state === "failed"
  const failedSteps = run.steps.filter((step) => step.status === "failed")
  return (
    <div className="mt-3 flex items-start justify-end gap-2 text-right">
      <span
        className={`mt-0.5 size-1.5 shrink-0 rounded-full ${
          failed ? "bg-destructive" : "bg-muted-foreground"
        }`}
      />
      <div className="min-w-0">
        <p className="text-xs font-medium">
          {run.failure === "BOT_ROUNDS_ROSTER_CHANGED"
            ? t("roundRosterChanged")
            : failed
              ? t("runFailed")
              : t("runStopped")}
        </p>
        {failedSteps.map((step) => (
          <p
            key={step.id}
            className="break-words text-xs text-muted-foreground"
          >
            {step.bot.name} ·{" "}
            <MemberError message={step.error ?? run.failure} />
          </p>
        ))}
      </div>
    </div>
  )
}

export function DiscussionLimit({ run }: { run: BotGroupRun }) {
  const t = useTranslations("BotGroups")
  const changed = run.failure === "BOT_ROUNDS_ROSTER_CHANGED"
  if (
    run.state !== "completed" ||
    (!changed && run.failure !== "Bot handoff limit reached")
  )
    return null
  return (
    <p role="status" className="mt-2 text-xs text-muted-foreground">
      {t(changed ? "roundRosterChanged" : "handoffLimit")}
    </p>
  )
}

function StepStatus({
  step,
  snapshot,
}: {
  step: BotGroupRunStep
  snapshot?: LiveSessionSnapshot
}) {
  const t = useTranslations("BotGroups")
  const statusLabels: Record<BotGroupRunStep["status"], string> = {
    queued: t("runStatus.queued"),
    starting: t("runStatus.starting"),
    running: t("runStatus.running"),
    waiting: t("runStatus.waiting"),
    completed: t("runStatus.completed"),
    failed: t("runStatus.failed"),
    stopped: t("runStatus.stopped"),
  }
  const label = statusLabels[step.status]
  const color =
    step.status === "failed"
      ? "text-destructive"
      : step.status === "waiting"
        ? "text-amber-700"
        : step.status === "completed"
          ? "text-emerald-700"
          : "text-muted-foreground"
  return (
    <div className="min-w-0">
      <span
        className={`inline-flex max-w-full items-center gap-1 text-xs ${color}`}
      >
        <span className="truncate font-medium">{step.bot.name}</span>
        <span>{label}</span>
        {step.error ? (
          <span className="truncate">
            <MemberError message={step.error} />
          </span>
        ) : null}
      </span>
      <StepActivity snapshot={snapshot} />
    </div>
  )
}

function StepActivity({ snapshot }: { snapshot?: LiveSessionSnapshot }) {
  const blocks = snapshot?.live_message?.content ?? []
  const text = blocks
    .filter((block) => block.kind === "text")
    .map((block) => (block.kind === "text" ? block.text : ""))
    .join("")
  const tools = snapshot?.active_tool_calls ?? []
  if (!text && tools.length === 0) return null
  return (
    <div className="mt-1 max-h-24 max-w-lg overflow-y-auto text-xs text-muted-foreground">
      {tools.length > 0 ? (
        <p className="truncate">
          {tools.map((tool) => tool.label).join(" · ")}
        </p>
      ) : null}
      {text ? <p className="whitespace-pre-wrap break-words">{text}</p> : null}
    </div>
  )
}
