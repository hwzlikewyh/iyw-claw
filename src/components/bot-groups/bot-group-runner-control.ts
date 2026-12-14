import {
  acpAnswerQuestion,
  acpRespondChannelConfirmation,
  acpRespondPermission,
} from "@/lib/api"
import { toErrorMessage } from "@/lib/app-error"
import { readMemberSnapshot } from "./bot-group-runner-worker"
import type { BotGroupRun, QuestionAnswer } from "@/lib/types"

interface ControlOptions {
  activeRuns: BotGroupRun[]
  onRefresh: () => void
  onError: (message: string | null) => void
}

type Address = { runId: number; stepId: number }

export function interactionControls({
  activeRuns,
  onRefresh,
  onError,
}: ControlOptions) {
  const respond = async (
    address: Address,
    action: (connection: string) => Promise<void>
  ) => {
    const run = activeRuns.find((item) => item.id === address.runId)
    const step = run?.steps.find((item) => item.id === address.stepId)
    if (!step) return
    try {
      onError(null)
      const snapshot = await readMemberSnapshot(step)
      if (snapshot) await action(snapshot.connection_id)
    } catch (cause) {
      onError(toErrorMessage(cause))
    } finally {
      onRefresh()
    }
  }
  return {
    respondPermission: (
      runId: number,
      stepId: number,
      requestId: string,
      optionId: string
    ) =>
      respond({ runId, stepId }, (connection) =>
        acpRespondPermission(connection, requestId, optionId)
      ),
    answerQuestion: (
      runId: number,
      stepId: number,
      questionId: string,
      answer: QuestionAnswer
    ) =>
      respond({ runId, stepId }, (connection) =>
        acpAnswerQuestion(connection, questionId, answer)
      ),
    respondConfirmation: (
      runId: number,
      stepId: number,
      id: string,
      confirmed: boolean
    ) =>
      respond({ runId, stepId }, (connection) =>
        acpRespondChannelConfirmation(connection, id, confirmed)
      ),
  }
}
