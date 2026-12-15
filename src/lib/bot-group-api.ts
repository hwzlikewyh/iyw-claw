import { getTransport } from "./transport"
import { onTransportReconnect, subscribe } from "./platform"
import type {
  AgentType,
  BotGroup,
  BotGroupMessage,
  BotGroupReplyMode,
  BotGroupRun,
  BotGroupTopic,
  BotCapabilityCeiling,
  BotProfile,
  PromptInputBlock,
} from "./types"

export type BotDeleteTarget =
  | { kind: "profile"; id: number }
  | { kind: "group"; id: number }
  | { kind: "topic"; id: number; groupId: number }

export async function deleteBotGroupItem(
  target: BotDeleteTarget,
  expectedName: string
): Promise<number> {
  return getTransport().call("delete_bot_group_item", {
    input: { target, expectedName },
  })
}

export async function listBotProfiles(): Promise<BotProfile[]> {
  return getTransport().call("list_bot_profiles")
}

export async function createBotProfile(input: {
  name: string
  description: string
  agentType: AgentType
  modelId?: string | null
  avatar?: number
  persona: string
  capabilities: BotCapabilityCeiling
}): Promise<BotProfile> {
  return getTransport().call("create_bot_profile", { input })
}

export async function updateBotProfile(input: BotProfile): Promise<BotProfile> {
  return getTransport().call("update_bot_profile", { input })
}

export async function listBotGroups(): Promise<BotGroup[]> {
  return getTransport().call("list_bot_groups")
}

export async function getConversationBotGroup(
  conversationId: number
): Promise<BotGroup | null> {
  return getTransport().call("get_conversation_bot_group", { conversationId })
}

export async function addConversationBot(
  conversationId: number,
  botId: number
): Promise<BotGroup> {
  return getTransport().call("add_conversation_bot", {
    input: { conversationId, botId },
  })
}

export async function createBotGroup(input: {
  name: string
  folderId: number | null
  folderPath?: string
  botIds: number[]
  replyMode: BotGroupReplyMode
  selectedBotId: number | null
  firstTopicTitle: string
}): Promise<BotGroup> {
  return getTransport().call("create_bot_group", { input })
}

export async function updateBotGroup(input: {
  id: number
  name: string
  replyMode: BotGroupReplyMode
  selectedBotId: number | null
}): Promise<BotGroup> {
  return getTransport().call("update_bot_group", { input })
}

export async function addBotGroupMember(
  groupId: number,
  botId: number
): Promise<BotGroup> {
  return getTransport().call("add_bot_group_member", {
    input: { groupId, botId },
  })
}

export async function removeBotGroupMember(
  groupId: number,
  botId: number
): Promise<BotGroup> {
  return getTransport().call("remove_bot_group_member", {
    input: { groupId, botId },
  })
}

export async function createBotGroupTopic(
  groupId: number,
  title: string
): Promise<BotGroupTopic> {
  return getTransport().call("create_bot_group_topic", {
    input: { groupId, title },
  })
}

export async function listBotGroupMessages(
  topicId: number
): Promise<BotGroupMessage[]> {
  return getTransport().call("list_bot_group_messages", { topicId })
}

export interface BotMemberPreferences {
  botId: number
  agentType: AgentType
  modeId: string | null
  configValues: Record<string, string>
}

export interface BotGroupRequest {
  rounds?: number
  replayFrom?: number
  conversationId?: number
  content: string
  preferences: BotMemberPreferences[]
  attachments: PromptInputBlock[]
}

export async function startBotGroupRun(
  input: BotGroupRequest & {
    topicId: number
    clientMessageId: string
  }
): Promise<BotGroupRun> {
  return getTransport().call("bot_group_start_run", { input })
}

export async function getActiveBotGroupRuns(
  topicId: number
): Promise<BotGroupRun[]> {
  return getTransport().call("bot_group_get_active_runs", { topicId })
}

export async function getBotGroupRunHistory(
  topicId: number
): Promise<BotGroupRun[]> {
  return getTransport().call("bot_group_get_run_history", { topicId })
}

export async function stopBotGroupRun(runId: number): Promise<string[]> {
  return getTransport().call("bot_group_stop_run", { runId })
}

export function watchBotGroups(
  kind: "changed" | "catalog",
  onChange: () => void
) {
  let closed = false
  let unregister: (() => void) | undefined
  const onReconnect = onTransportReconnect(onChange)
  void subscribe("bot-groups://" + kind, onChange)
    .then((dispose) => {
      if (closed) dispose()
      else {
        unregister = dispose
        onChange()
      }
    })
    .catch(() => {
      if (!closed) onChange()
    })
  return () => {
    closed = true
    onReconnect?.()
    unregister?.()
  }
}
