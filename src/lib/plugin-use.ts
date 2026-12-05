import { useTabStore } from "@/stores/tab-store"
import { getTransport } from "./transport"
import { prepareDraftPluginContext } from "./plugin-draft-context"
import {
  inspectPluginRecovery,
  applyPluginRecovery,
  type PluginRecoveryReview,
} from "./plugin-recovery"
import {
  changePluginPreparation,
  readPluginPreparation,
} from "./plugin-preparation"
import {
  inventoryPluginChoices,
  loadComposerPluginInventory,
  type ComposerPluginChoice,
} from "./composer-plugins"
import type {
  SkillActivationSetResult,
  AgentType,
  LogicalSkillInventoryItem,
} from "./types"

export interface PluginUseContext {
  tabId: string
  transport: ReturnType<typeof getTransport>
  current: () => boolean
}

export async function preparePluginUse(
  plugin: { id: string; version: string; label: string },
  context: PluginUseContext,
  intent?: "open"
) {
  const tab = useTabStore
    .getState()
    .tabs.find((tab) => tab.id === context.tabId)
  if (!tab || !context.current()) return null
  const conversationId =
    tab.conversationId ?? (await prepareDraftPluginContext(context.tabId))
  if (!context.current()) return null
  let view = await readPluginPreparation(
    { marketSkillId: plugin.id, conversationId },
    context.transport
  )
  if (!context.current()) return null
  if (view.installedVersion !== plugin.version)
    throw Error("插件版本已变化，请刷新后重试")
  let recovery: PluginRecoveryReview | undefined
  if (view.state === "blocked") {
    const review = await inspectPluginRecovery(plugin.id, context.transport)
    if (!context.current()) return null
    if (
      review.state === "ready" &&
      review.reviewToken &&
      review.version === plugin.version &&
      (intent === "open" ||
        (!review.scopeChanged &&
          !review.resetPermissions &&
          review.credentialsRetained))
    ) {
      await applyPluginRecovery(
        plugin.id,
        review.reviewToken,
        context.transport
      )
      if (!context.current()) return null
      view = await readPluginPreparation(
        { marketSkillId: plugin.id, conversationId },
        context.transport
      )
      if (!context.current()) return null
      if (view.installedVersion !== plugin.version)
        throw Error("插件版本已变化，请重新选择")
    } else {
      recovery = review
    }
  }
  if (
    ["permission_required", "disabled"].includes(view.state) &&
    view.contextToken
  ) {
    view = await changePluginPreparation(
      {
        marketSkillId: plugin.id,
        conversationId,
        contextToken: view.contextToken,
      },
      true,
      context.transport
    )
  }
  return context.current() ? { conversationId, view, recovery } : null
}

// 只启用用户本次选择的插件技能，使用既有库存校验与投影流程。
export async function preparePluginSkills(
  choice: ComposerPluginChoice,
  context: PluginUseContext
) {
  const tab = useTabStore
    .getState()
    .tabs.find((item) => item.id === context.tabId)
  if (!tab || !context.current()) return null
  const target = {
    agentType: tab.agentType,
    workspacePath: tab.workingDir ?? null,
  }
  let data = await loadComposerPluginInventory(context.transport, target)
  let changed = false
  for (const skill of data.inventory.skills) {
    if (!context.current()) return null
    if (
      !skill.observations.some(
        (item) =>
          item.marketSkillId === choice.id && item.pluginSlug === choice.slug
      )
    )
      continue
    const state = skill.agentStates.find(
      (item) => item.agentType === tab.agentType
    )
    if (state?.actualEnabled && state.effectiveEnabled) continue
    await enableSkill(skill, target, context.transport)
    changed = true
  }
  if (!context.current()) return null
  if (changed)
    data = await loadComposerPluginInventory(context.transport, target)
  const fresh = inventoryPluginChoices(data, tab.agentType).find(
    (item) => item.id === choice.id
  )
  if (
    !fresh ||
    fresh.blocked ||
    fresh.version !== choice.version ||
    fresh.slug !== choice.slug ||
    choice.skills.some(
      (skill) => !fresh.skills.some((entry) => entry.id === skill.id)
    )
  )
    throw Error("插件或技能状态已变化，请刷新后重试")
  return { ...choice, skills: fresh.skills, blocked: false }
}

async function enableSkill(
  skill: LogicalSkillInventoryItem,
  target: { agentType: AgentType; workspacePath: string | null },
  transport: ReturnType<typeof getTransport>
) {
  const result = await transport.call<SkillActivationSetResult>(
    "skill_activation_set",
    {
      request: {
        skillId: skill.skillId,
        scope: skill.scope,
        ...target,
        enabled: true,
        expectedRevision: null,
        syncMode: null,
      },
    }
  )
  if (result.error) throw Error(result.error)
}
