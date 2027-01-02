import { skillToReference } from "@/components/chat/composer/invocation-reference"
import type { ReferenceAttrs } from "@/components/chat/composer/types"
import type { PluginUseContext } from "@/lib/plugin-use"
import {
  inventoryPluginChoices,
  loadComposerPluginInventory,
  type ComposerPluginChoice,
} from "@/lib/composer-plugins"
import {
  activateInventorySkill,
  preparePluginSkills,
  preparePluginUse,
} from "@/lib/plugin-use"
import {
  getInstalledMarketInfo,
  type SkillMarketV2Item,
} from "@/lib/skill-market"
import { readInstalledPlugins } from "@/lib/plugin-panel"
import type { PluginPreparation } from "@/lib/plugin-preparation"
import type {
  AgentSkillItem,
  AgentSkillsListResult,
  AgentType,
  LogicalSkillInventoryItem,
  SkillInventorySnapshot,
} from "@/lib/types"
import type { Transport } from "@/lib/transport"

export type MarketReferenceTarget =
  | {
      kind: "skill"
      skillId: string
      label: string
      scope?: AgentSkillItem["scope"]
      marketSkillId?: string | null
    }
  | { kind: "market-item"; item: SkillMarketV2Item }
  | { kind: "connector"; id: string; label: string }

export function marketReferenceKey(target: MarketReferenceTarget): string {
  if (target.kind === "skill")
    return `skill:${target.scope ?? "global"}:${target.skillId}`
  if (target.kind === "connector") return `connector:${target.id}`
  return `${target.item.packageType}:${target.item.id}`
}

export function inventoryReferenceTarget(
  skill: LogicalSkillInventoryItem
): MarketReferenceTarget {
  const market = skill.observations.find((item) => item.marketSkillId)
  return {
    kind: "skill",
    skillId: skill.skillId,
    label: skill.name,
    scope: skill.scope,
    marketSkillId: market?.marketSkillId,
  }
}

export async function createSkillReference(
  target: Extract<MarketReferenceTarget, { kind: "skill" }>,
  input: {
    tabId: string
    agentType: AgentType
    workspacePath: string | null
    transport: Transport
  }
): Promise<ReferenceAttrs> {
  const snapshot = await input.transport.call<SkillInventorySnapshot>(
    "skill_inventory_list",
    { workspacePath: input.workspacePath }
  )
  const skill = findInventorySkill(snapshot, target)
  if (!skill) throw new Error("找不到所选技能，请检查安装记录和来源")
  const source = skill.observations.find(
    (item) => item.marketSkillId === target.marketSkillId
  )
  if (source?.pluginSlug) await requireAvailablePlugin(input.transport, source)
  await activateInventorySkill(skill, input, {
    transport: input.transport,
    revision: snapshot.revision,
  })

  const listed = await input.transport.call<AgentSkillsListResult>(
    "acp_list_agent_skills",
    {
      agentType: input.agentType,
      workspacePath: input.workspacePath,
      includeDisabled: true,
    }
  )
  if (!listed.supported) throw new Error("当前助手不支持技能")
  const agentSkill = listed.skills.find(
    (item) => item.id === skill.skillId && item.scope === skill.scope
  )
  if (!agentSkill?.enabled)
    throw new Error("所选技能尚未在当前助手启用，请检查依赖")
  const installed = getInstalledMarketInfo(agentSkill)
  if (
    target.marketSkillId &&
    (installed.marketId !== target.marketSkillId ||
      installed.version !== source?.installedVersion)
  )
    throw new Error("所选技能的来源或版本已更新，请重新选择")
  return skillToReference(agentSkill, input.agentType === "codex" ? "$" : "/")
}

async function requireAvailablePlugin(
  transport: Transport,
  source: LogicalSkillInventoryItem["observations"][number]
) {
  const apps = await readInstalledPlugins(transport)
  const available = apps.some(
    (app) =>
      app.pluginId === source.marketSkillId &&
      app.pluginSlug === source.pluginSlug &&
      app.version === source.installedVersion &&
      app.state !== "unavailable"
  )
  if (!available) throw new Error("当前插件不可用，请检查安装、所属组织和授权")
}

function findInventorySkill(
  snapshot: SkillInventorySnapshot,
  target: Extract<MarketReferenceTarget, { kind: "skill" }>
): LogicalSkillInventoryItem | undefined {
  // 一个插件的多个组件共用市场编号，单独引用技能时必须匹配用户点选的组件。
  return snapshot.skills.find(
    (skill) =>
      skill.skillId === target.skillId &&
      (!target.scope || skill.scope === target.scope) &&
      (!target.marketSkillId ||
        skill.observations.some(
          (item) => item.marketSkillId === target.marketSkillId
        ))
  )
}

export async function prepareMarketPluginReference(
  item: SkillMarketV2Item,
  input: {
    tabId: string
    agentType: AgentType
    workspacePath: string | null
    transport: Transport
    isCurrent: () => boolean
    stateMessage: (state: PluginPreparation["state"]) => string
    instruction: (name: string) => string
  }
): Promise<{ plugin: ComposerPluginChoice; instruction: string } | null> {
  const inventory = await loadComposerPluginInventory(input.transport, {
    agentType: input.agentType,
    workspacePath: input.workspacePath,
  })
  const choice = inventoryPluginChoices(inventory, input.agentType).find(
    (plugin) =>
      plugin.id === item.id && plugin.version === item.installedVersion
  )
  if (!choice)
    throw new Error(`Installed plugin "${item.displayName}" was not found`)
  choice.label = item.displayName
  choice.iconUrl = item.iconUrl

  const context: PluginUseContext = {
    tabId: input.tabId,
    transport: input.transport,
    current: input.isCurrent,
  }
  const prepared = await preparePluginUse(choice, context)
  if (!prepared || !input.isCurrent()) return null
  if (!["unchecked", "legacy"].includes(prepared.view.state))
    throw new Error(input.stateMessage(prepared.view.state))
  const plugin = await preparePluginSkills(choice, context)
  if (!plugin || !input.isCurrent()) return null
  return { plugin, instruction: input.instruction(plugin.label) }
}
