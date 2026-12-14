import { acpGetSessionSnapshot } from "@/lib/api"
import {
  getActiveBotGroupRuns,
  getBotGroupRunHistory,
  listBotGroupMessages,
} from "@/lib/bot-group-api"
import type {
  BotGroupRun,
  BotGroupRunStep,
  LiveSessionSnapshot,
} from "@/lib/types"

export async function readTopic(topicId: number) {
  const [activeRuns, historyRuns, messages] = await Promise.all([
    getActiveBotGroupRuns(topicId),
    getBotGroupRunHistory(topicId),
    listBotGroupMessages(topicId),
  ])
  return { activeRuns, historyRuns, messages }
}

export async function readMemberSnapshot(step: BotGroupRunStep) {
  if (!step.connectionId || !step.workspace) return null
  if (step.status !== "running" && step.status !== "waiting") return null
  const snapshot = await acpGetSessionSnapshot(step.connectionId)
  if (
    !snapshot ||
    snapshot.connection_id !== step.connectionId ||
    snapshot.conversation_id !== step.conversationId ||
    snapshot.folder_id !== step.workspace.folderId
  )
    return null
  return snapshot
}

export async function readActiveSnapshots(runs: BotGroupRun[]) {
  const snapshots: Record<number, LiveSessionSnapshot> = {}
  const steps = runs.flatMap((run) => run.steps)
  await Promise.allSettled(
    steps.map(async (step) => {
      const snapshot = await readMemberSnapshot(step)
      if (snapshot) snapshots[step.id] = snapshot
    })
  )
  return snapshots
}
