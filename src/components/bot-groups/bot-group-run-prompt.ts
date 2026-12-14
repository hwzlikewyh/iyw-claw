"use client"

import { useCallback, useEffect, useState } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import {
  loadFixedAgentOptions,
  refreshFixedAgentOptions,
} from "@/lib/fixed-agent-options"
import {
  buildAgentOptionsSnapshot,
  getCachedGatewayModels,
} from "@/lib/gateway-model-catalog"
import { isContextBudgetConfigId } from "@/lib/model-context-window"
import { isReasoningConfigOption } from "@/lib/model-config-groups"
import {
  getSavedPrefsForConnect,
  getSavedModelConfigPreferences,
} from "@/lib/selector-prefs-storage"
import type { BotMemberPreferences } from "@/lib/bot-group-api"
import type { BotProfile, AgentOptionsSnapshot } from "@/lib/types"

type Choices = Record<string, string>
interface MemberOverrides {
  modeId?: string
  config?: Choices
  modelConfig?: Record<string, Choices>
}

function storageKey(topicId: number, bot: BotProfile) {
  return `iyw-claw.bot-groups.options.${topicId}.${bot.id}.${bot.agentType}`
}

function readOverrides(key: string): MemberOverrides {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "{}") ?? {}
  } catch {
    return {}
  }
}

// 从普通会话的偏好起步。这里的更改限于当前 Bot 和话题，不能改变其他成员的权限模式。
function preferences(bot: BotProfile, topicId: number) {
  const key = storageKey(topicId, bot)
  const overrides = readOverrides(key)
  const saved = getSavedPrefsForConnect(bot.agentType)
  const config: Choices = {
    ...saved.configValues,
    ...(bot.modelId ? { model: bot.modelId } : {}),
    ...overrides.config,
  }
  const modelValues = getSavedModelConfigPreferences(bot.agentType)
  for (const [id, values] of Object.entries(overrides.modelConfig ?? {})) {
    modelValues[id] = { ...modelValues[id], ...values }
  }
  const options = buildAgentOptionsSnapshot(
    bot.agentType,
    getCachedGatewayModels(bot.agentType),
    config,
    modelValues
  )
  const mode = options.modes?.available_modes.find(
    ({ id }) => id === overrides.modeId
  )
  const modeId = mode?.id ?? saved.modeId
  return { key, config, modeId, options }
}

export function memberPreferences(
  bot: BotProfile,
  topicId: number
): BotMemberPreferences {
  const { modeId, config, options } = preferences(bot, topicId)
  const configValues = Object.fromEntries(
    options.config_options.map((option) => [
      option.id,
      option.kind.current_value,
    ])
  )
  if (config.__iyw_response_style)
    configValues.__iyw_response_style = config.__iyw_response_style
  return { botId: bot.id, agentType: bot.agentType, modeId, configValues }
}

function changeOption(
  current: MemberOverrides,
  options: AgentOptionsSnapshot,
  {
    id,
    value,
    behaviorModel,
  }: { id: string; value: string; behaviorModel?: string }
): MemberOverrides {
  const option = options.config_options.find((item) => item.id === id)
  const model =
    behaviorModel ??
    current.config?.model ??
    options.config_options.find((item) => item.id === "model")?.kind
      .current_value
  if (
    model &&
    ((option && isReasoningConfigOption(option)) || isContextBudgetConfigId(id))
  ) {
    return {
      ...current,
      modelConfig: {
        ...current.modelConfig,
        [model]: { ...current.modelConfig?.[model], [id]: value },
      },
    }
  }
  return { ...current, config: { ...current.config, [id]: value } }
}

export function useBotAgentOptions(bot: BotProfile | null, topicId: number) {
  const t = useTranslations("Folder.chat.messageInput")
  const [, redraw] = useState(0)
  const [loading, setLoading] = useState(false)
  const agent = bot?.agentType
  const refresh = useCallback(() => redraw((version) => version + 1), [])
  const unavailable = () => toast.error(t("modelPicker.modelFailed"))
  useEffect(() => {
    if (!agent) return
    let disposed = false
    const update = () => {
      if (!disposed) refresh()
    }
    void loadFixedAgentOptions(agent).then(update, update)
    return () => {
      disposed = true
    }
  }, [agent, refresh])

  if (!bot || !agent) return null
  const { key, modeId, options } = preferences(bot, topicId)

  function save(next: MemberOverrides) {
    try {
      localStorage.setItem(key, JSON.stringify(next))
      refresh()
    } catch {
      unavailable()
    }
  }

  function onModelListOpen() {
    if (!agent || loading) return
    setLoading(true)
    void refreshFixedAgentOptions(agent)
      .then(refresh, unavailable)
      .finally(() => setLoading(false))
  }

  return {
    modes: options.modes?.available_modes,
    selectedModeId: modeId ?? options.modes?.current_mode_id,
    configOptions: options.config_options,
    configOptionsLoading: loading,
    onModeChange: (next: string) =>
      save({ ...readOverrides(key), modeId: next }),
    onConfigOptionChange: (id: string, value: string, behaviorModel?: string) =>
      save(
        changeOption(readOverrides(key), options, { id, value, behaviorModel })
      ),
    onModelListOpen,
  }
}
