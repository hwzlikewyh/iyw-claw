import { skillToReference } from "@/components/chat/composer/invocation-reference"
import type { ReferenceAttrs } from "@/components/chat/composer/types"
import type { PluginUseContext } from "@/lib/plugin-use"
import {
  inventoryPluginChoices,
  loadComposerPluginInventory,
  type ComposerPluginChoice,
} from "@/lib/composer-plugins"
import { preparePluginSkills, preparePluginUse } from "@/lib/plugin-use"
import type { SkillMarketV2Item } from "@/lib/skill-market"
import type { PluginPreparation } from "@/lib/plugin-preparation"
import type {
  AgentSkillItem,
  AgentSkillsListResult,
  AgentType,
  LogicalSkillInventoryItem,
  SkillActivationSetResult,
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
  if (!skill) throw new Error(`Installed Skill "${target.label}" was not found`)
  await enableSkillForAgent(skill, snapshot, input)

  const listed = await input.transport.call<AgentSkillsListResult>(
    "acp_list_agent_skills",
    {
      agentType: input.agentType,
      workspacePath: input.workspacePath,
      includeDisabled: true,
    }
  )
  if (!listed.supported) throw new Error("This Agent cannot use Skills")
  const agentSkill = listed.skills.find(
    (item) => item.id === skill.skillId && item.scope === skill.scope
  )
  if (!agentSkill?.enabled)
    throw new Error(`Skill "${target.label}" is not enabled for this Agent`)
  return skillToReference(agentSkill, input.agentType === "codex" ? "$" : "/")
}

function findInventorySkill(
  snapshot: SkillInventorySnapshot,
  target: Extract<MarketReferenceTarget, { kind: "skill" }>
): LogicalSkillInventoryItem | undefined {
  const marketMatch = target.marketSkillId
    ? snapshot.skills.find((skill) =>
        skill.observations.some(
          (observation) => observation.marketSkillId === target.marketSkillId
        )
      )
    : undefined
  return (
    marketMatch ??
    snapshot.skills.find(
      (skill) =>
        skill.skillId === target.skillId &&
        (!target.scope || skill.scope === target.scope)
    )
  )
}

async function enableSkillForAgent(
  skill: LogicalSkillInventoryItem,
  snapshot: SkillInventorySnapshot,
  input: {
    agentType: AgentType
    workspacePath: string | null
    transport: Transport
  }
): Promise<void> {
  const state = skill.agentStates.find(
    (item) => item.agentType === input.agentType
  )
  if (state?.actualEnabled) return
  const result = await input.transport.call<SkillActivationSetResult>(
    "skill_activation_set",
    {
      request: {
        skillId: skill.skillId,
        scope: skill.scope,
        workspacePath: input.workspacePath,
        agentType: input.agentType,
        enabled: true,
        expectedRevision: snapshot.revision,
        syncMode: null,
      },
    }
  )
  if (result.error) throw new Error(result.error)
  if (!result.actualEnabled)
    throw new Error(`Could not enable Skill "${skill.name}" for this Agent`)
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
