"use client"

import { Check, ShieldAlert, X } from "lucide-react"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { PermissionDetails } from "@/components/chat/permission-details"
import { permissionSummary } from "@/components/chat/permission-summary"
import { parsePermissionToolCall } from "@/lib/permission-request"
import { resolvePermissionOptionLabel } from "@/lib/permission-option-label"
import type {
  BotGroupRunStep,
  LiveSessionSnapshot,
  QuestionAnswer,
} from "@/lib/types"
import { BotGroupPendingQuestion } from "./bot-group-pending-question"

interface BotGroupPendingInteractionProps {
  runId: number
  step: BotGroupRunStep
  snapshot: LiveSessionSnapshot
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

export function BotGroupPendingInteraction(
  props: BotGroupPendingInteractionProps
) {
  const { runId, step, snapshot } = props
  const permission = snapshot.pending_permission
  if (permission) return <PermissionRequest {...props} />
  const question = snapshot.pending_question
  if (question) {
    return (
      <BotGroupPendingQuestion
        runId={runId}
        step={step}
        question={question}
        onSubmit={props.onQuestion}
      />
    )
  }
  const confirmation = snapshot.pending_channel_confirmation
  if (confirmation) return <ChannelConfirmation {...props} />
  return null
}

function PermissionRequest(props: BotGroupPendingInteractionProps) {
  const t = useTranslations("BotGroups")
  const permission = props.snapshot.pending_permission
  if (!permission) return null
  const parsed = parsePermissionToolCall(permission.tool_call)
  return (
    <section className="border-t border-border px-3 py-2" aria-live="polite">
      <PendingHeading>
        {t("approvalRequired", { bot: props.step.bot.name })}
      </PendingHeading>
      <p className="mb-2 text-sm font-medium">
        {permissionSummary(permission.tool_call) ?? parsed.title}
      </p>
      <PermissionDetails parsed={parsed} />
      <div className="flex flex-wrap gap-2">
        {permission.options.map((option) => (
          <Button
            key={option.option_id}
            size="sm"
            variant={option.kind === "allow_once" ? "default" : "outline"}
            onClick={() =>
              void props.onPermission(
                props.runId,
                props.step.id,
                permission.request_id,
                option.option_id
              )
            }
          >
            <PermissionOptionLabel option={option} />
          </Button>
        ))}
      </div>
    </section>
  )
}

function ChannelConfirmation(props: BotGroupPendingInteractionProps) {
  const t = useTranslations("BotGroups")
  const confirmation = props.snapshot.pending_channel_confirmation
  if (!confirmation) return null
  return (
    <section className="border-t border-border px-3 py-2" aria-live="polite">
      <PendingHeading>
        {t("approvalRequired", { bot: props.step.bot.name })}
      </PendingHeading>
      <p className="mb-2 text-xs text-muted-foreground">
        {t("confirmationPrompt", { channel: confirmation.channel_name })}
      </p>
      <div className="flex gap-2">
        <Button
          size="sm"
          variant="outline"
          onClick={() =>
            void props.onConfirmation(
              props.runId,
              props.step.id,
              confirmation.confirmation_id,
              false
            )
          }
        >
          <X className="size-3.5" />
          {t("deny")}
        </Button>
        <Button
          size="sm"
          onClick={() =>
            void props.onConfirmation(
              props.runId,
              props.step.id,
              confirmation.confirmation_id,
              true
            )
          }
        >
          <Check className="size-3.5" />
          {t("confirm")}
        </Button>
      </div>
    </section>
  )
}

function PendingHeading({ children }: { children: string }) {
  return (
    <div className="mb-2 flex items-center gap-2 text-xs font-medium">
      <ShieldAlert className="size-3.5 text-amber-600" />
      {children}
    </div>
  )
}

function PermissionOptionLabel({
  option,
}: {
  option: NonNullable<
    LiveSessionSnapshot["pending_permission"]
  >["options"][number]
}) {
  const t = useTranslations("Folder.chat.permissionDialog")
  const label = resolvePermissionOptionLabel(option)
  if (!label) return option.name
  if (label.command) {
    return t("options.allowCommandsStartingWith", { command: label.command })
  }
  switch (label.key) {
    case "allowOnce":
      return t("options.allowOnce")
    case "allowForSession":
      return t("options.allowForSession")
    case "allowAlways":
      return t("options.allowAlways")
    case "reject":
      return t("options.reject")
    case "rejectAlways":
      return t("options.rejectAlways")
    case "allowCommandsStartingWith":
      return option.name
  }
}
