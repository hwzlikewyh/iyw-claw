import { useTabStore } from "@/stores/tab-store"
import { getTransport } from "./transport"
import { toErrorMessage } from "./app-error"
import { prepareDraftPluginContext } from "./plugin-draft-context"
import {
  changePluginPreparation,
  readPluginPreparation,
  type PluginPreparation,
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
  review?: (view: PluginPreparation) => Promise<boolean>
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
  checkPreparation(plugin.version, view)
  if (
    ["permission_required", "disabled"].includes(view.state) &&
    view.contextToken
  ) {
    if (review && (!(await review(view)) || !context.current())) return null
    view = await changePluginPreparation(
      {
        marketSkillId: plugin.id,
        conversationId,
        contextToken: view.contextToken,
      },
      true,
      context.transport
    )
    if (!context.current()) return null
    checkPreparation(plugin.version, view)
  }
  return context.current() ? { conversationId, view } : null
}

function checkPreparation(version: string, view: PluginPreparation) {
  if (view.installedVersion !== version)
    throw Error("插件版本已更新，请重新选择插件")
  if (view.issues.includes("plugin_unavailable"))
    throw Error("插件或技能文件不可用，请检查所属组织并在能力市场修复安装")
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
  const read = () => loadComposerPluginInventory(context.transport, target)
  let data = await read()
  if (!context.current()) return null
  const skills = pluginSkills(choice, data)
  const checked = { choice, skills }
  let revision = data.inventory.revision
  let changed = false
  for (const skill of skills) {
    if (!context.current()) return null
    try {
      const next = await activateInventorySkill(skill, target, {
        transport: context.transport,
        revision,
      })
      if (!next) continue
      revision = next
    } catch (error) {
      if (!toErrorMessage(error).includes("Skill inventory changed"))
        throw error
      if (!context.current()) return null
      // 只读复核并发启用的结果，不能用过期选择覆盖另一窗口的禁用或更新。
      const latest = await read()
      if (!context.current()) return null
      pluginSkills(choice, latest)
      return verifiedChoice(checked, latest, target.agentType)
    }
    changed = true
  }
  if (!context.current()) return null
  if (changed) data = await read()
  if (!context.current()) return null
  return verifiedChoice(checked, data, tab.agentType)
}

function enabled(skill: LogicalSkillInventoryItem, agentType: AgentType) {
  const state = skill.agentStates.find((item) => item.agentType === agentType)
  return state?.actualEnabled && state.effectiveEnabled
}

function pluginSkills(
  choice: ComposerPluginChoice,
  data: Awaited<ReturnType<typeof loadComposerPluginInventory>>
) {
  const app = data.apps.find(
    (entry) => entry.pluginId === choice.id && entry.pluginSlug === choice.slug
  )
  if (!app || app.state === "unavailable")
    throw Error("当前插件不可用，请检查安装、所属组织和授权")
  if (app.version !== choice.version)
    throw Error("插件版本已更新，请重新选择插件")
  const skills = data.inventory.skills.filter((skill) => {
    const source = skill.observations.find(
      (item) =>
        item.marketSkillId === choice.id && item.pluginSlug === choice.slug
    )
    if (!source) return false
    ensureSkillAvailable(skill)
    if (source.installedVersion !== choice.version)
      throw Error("插件技能版本与安装记录不一致，请在能力市场修复安装")
    return true
  })
  if (
    choice.skills.some(
      (item) =>
        !skills.some(
          (skill) => skill.skillId === item.id && skill.scope === item.scope
        )
    )
  )
    throw Error("找不到原来的插件技能，请在能力市场修复安装")
  return skills
}

function ensureSkillAvailable(skill: LogicalSkillInventoryItem) {
  if (skill.conflict || skill.duplicate)
    throw Error("技能存在重名或内容冲突，请在能力市场检查技能来源")
  if (!skill.pluginAvailable)
    throw Error("当前插件不可用，请检查所属组织及插件授权")
  if (skill.staleMarketRecord)
    throw Error("技能与安装记录不一致，请在能力市场修复安装")
}

function verifiedChoice(
  {
    choice,
    skills,
  }: { choice: ComposerPluginChoice; skills: LogicalSkillInventoryItem[] },
  data: Awaited<ReturnType<typeof loadComposerPluginInventory>>,
  agentType: AgentType
) {
  const fresh = inventoryPluginChoices(data, agentType).find(
    (item) => item.id === choice.id
  )
  if (!fresh || fresh.slug !== choice.slug)
    throw Error("当前账号下找不到所选插件，请检查安装和组织")
  if (fresh.version !== choice.version)
    throw Error("插件版本已更新，请重新选择插件")
  const missing = skills.some(
    (skill) =>
      !fresh.skills.some(
        (entry) => entry.id === skill.skillId && entry.scope === skill.scope
      )
  )
  if (fresh.blocked || missing)
    throw Error("当前助手未能加载插件技能，请在能力市场检查启用状态和依赖")
  return { ...choice, skills: fresh.skills, blocked: false }
}

export async function activateInventorySkill(
  skill: LogicalSkillInventoryItem,
  target: { agentType: AgentType; workspacePath: string | null },
  {
    transport,
    revision,
  }: Pick<PluginUseContext, "transport"> & { revision: string }
) {
  ensureSkillAvailable(skill)
  if (enabled(skill, target.agentType)) return null
  const result = await transport.call<SkillActivationSetResult>(
    "skill_activation_set",
    {
      request: {
        skillId: skill.skillId,
        scope: skill.scope,
        agentType: target.agentType,
        workspacePath: target.workspacePath,
        enabled: true,
        expectedRevision: revision,
        syncMode: null,
      },
    }
  )
  if (result.error) throw Error(result.error)
  if (
    result.status !== "in_sync" ||
    !result.effectiveEnabled ||
    !result.actualEnabled ||
    result.skillId !== skill.skillId ||
    result.scope !== skill.scope ||
    result.agentType !== target.agentType ||
    !result.requestedEnabled ||
    !result.revision
  )
    throw Error("技能未能启用，请在能力市场核对技能依赖和可用范围")
  return result.revision
}
