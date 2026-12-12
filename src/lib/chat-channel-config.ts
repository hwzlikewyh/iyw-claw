import type { AgentType, ChannelType } from "@/lib/types"

export function readGroupAutoReplyEnabled(configJson: string): boolean | null {
  try {
    const config = JSON.parse(configJson)
    if (!config || Array.isArray(config) || typeof config !== "object") {
      return null
    }
    return (
      config.group_auto_reply_enabled === undefined ||
      config.group_auto_reply_enabled === true
    )
  } catch {
    return null
  }
}

interface ChatChannelConfigFields {
  appId: string
  baseUrl: string
  botId: string
  chatId: string
  clientId: string
  /** Channel-level default agent; `null` falls through to the folder default. */
  defaultAgentType: AgentType | null
  groupAutoReplyEnabled?: boolean
}

export function buildChatChannelConfig(
  channelType: ChannelType,
  fields: ChatChannelConfigFields
): string {
  const base: Record<string, unknown> = fields.defaultAgentType
    ? { default_agent_type: fields.defaultAgentType }
    : {}
  if (channelType === "weixin") {
    return JSON.stringify({ ...base, base_url: fields.baseUrl })
  }
  if (channelType === "wecom") {
    // Credentials live in wecom-cli (QR auth); the optional chat id only
    // targets app-initiated notifications like the daily report.
    return JSON.stringify({
      ...base,
      default_chatid: fields.chatId,
      default_chat_type: 1,
    })
  }
  if (channelType === "wecom_ai_bot") {
    return JSON.stringify({
      ...base,
      bot_id: fields.botId,
      default_chatid: fields.chatId,
      default_chat_type: 1,
    })
  }
  if (channelType === "dingtalk") {
    return JSON.stringify({ ...base, client_id: fields.clientId })
  }
  return JSON.stringify({
    ...base,
    app_id: fields.appId,
    chat_id: fields.chatId,
  })
}

/**
 * Field-level patch for `updateChatChannel` (IYW-CHANNEL-004/005). Unlike
 * `buildChatChannelConfig`, this never rebuilds the stored config: only the
 * fields the edit dialog actually owns are sent, so backend-owned fields
 * (`channel_workspace_root`, `base_url` written by QR auth, unknown fields)
 * survive an edit untouched.
 *
 * `defaultAgentType: null` is an explicit deletion (the merge treats null as
 * "remove the key"), matching the "no default agent" choice.
 */
export function buildChatChannelConfigPatch(
  channelType: ChannelType,
  fields: ChatChannelConfigFields
): string {
  const patch: Record<string, unknown> = {
    defaultAgentType: fields.defaultAgentType ?? null,
  }
  if (channelType === "lark") {
    patch.appId = fields.appId
    patch.chatId = fields.chatId
  }
  if (channelType === "wecom_ai_bot") {
    patch.botId = fields.botId
    if (fields.groupAutoReplyEnabled !== undefined) {
      patch.groupAutoReplyEnabled = fields.groupAutoReplyEnabled
    }
    patch.defaultChatid = fields.chatId
    patch.defaultChatType = 1
  }
  if (channelType === "dingtalk") {
    patch.clientId = fields.clientId
  }
  // wecom: chat id is not editable in the edit dialog (auth lives in
  // wecom-cli); weixin: base_url is written by QR auth, never here.
  return JSON.stringify(patch)
}
