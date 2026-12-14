"use client"

import { useTranslations } from "next-intl"
import { AskQuestionCard } from "@/components/chat/ask-question-card"
import type {
  BotGroupRunStep,
  LiveSessionSnapshot,
  QuestionAnswer,
} from "@/lib/types"

export function BotGroupPendingQuestion({
  runId,
  step,
  question,
  onSubmit,
}: {
  runId: number
  step: BotGroupRunStep
  question: NonNullable<LiveSessionSnapshot["pending_question"]>
  onSubmit: (
    runId: number,
    stepId: number,
    questionId: string,
    answer: QuestionAnswer
  ) => Promise<void>
}) {
  const t = useTranslations("BotGroups")
  return (
    <div className="px-3 py-3">
      <AskQuestionCard
        question={question}
        title={t("questionRequired", { bot: step.bot.name })}
        onAnswer={(questionId, answer) =>
          onSubmit(runId, step.id, questionId, answer)
        }
      />
    </div>
  )
}
