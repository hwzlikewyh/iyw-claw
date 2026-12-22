"use client"

import {
  createContext,
  useCallback,
  useContext,
  useRef,
  useState,
  type ReactNode,
} from "react"
import { MessageCircle } from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import { ConnectorMigrationDialog } from "@/components/connectors/connector-migration-dialog"
import { useTabStore } from "@/contexts/tab-context"
import { useMarketDraft } from "./use-market-draft"
import { getTransport, type Transport } from "@/lib/transport"
import {
  emitAppendTextToSession,
  emitInsertPluginReferenceToSession,
  emitInsertReferenceToSession,
} from "@/lib/session-attachment-events"
import {
  getConversationConnectors,
  prepareConnectorConversation,
  setConversationConnectors,
} from "@/lib/conversation-connectors"
import { toErrorMessage } from "@/lib/app-error"
import {
  createSkillReference,
  marketReferenceKey,
  prepareMarketPluginReference,
  type MarketReferenceTarget,
} from "./market-reference-actions"
import type { SkillMarketV2Item } from "@/lib/skill-market"
import type { PluginPreparation } from "@/lib/plugin-preparation"

interface PendingMigration {
  target: Extract<MarketReferenceTarget, { kind: "connector" }>
  tabId: string
}

interface ReferenceContextValue {
  activeTabId: string | null
  busyKey: string | null
  reference: (target: MarketReferenceTarget) => Promise<void>
}

const ReferenceContext = createContext<ReferenceContextValue | null>(null)

export function MarketConversationReferenceProvider({
  children,
}: {
  children: ReactNode
}) {
  const insertDraft = useMarketDraft()
  const activeTabId = useTabStore((state) => state.activeTabId)
  const [busyKey, setBusyKey] = useState<string | null>(null)
  const [pendingMigration, setPendingMigration] =
    useState<PendingMigration | null>(null)
  const busyRef = useRef(false)
  const messages = useReferenceMessages()
  const handlers = useReferenceHandlers({
    activeTabId,
    pendingMigration,
    busyRef,
    setBusyKey,
    setPendingMigration,
    insertDraft,
    messages,
  })

  return (
    <ReferenceContext.Provider
      value={{ activeTabId, busyKey, reference: handlers.reference }}
    >
      {children}
      <ConnectorMigrationDialog
        open={pendingMigration !== null}
        busy={busyKey !== null}
        onCancel={() => setPendingMigration(null)}
        onConfirm={handlers.confirmMigration}
      />
    </ReferenceContext.Provider>
  )
}

interface ReferenceMessages {
  connectorPrompt: (name: string) => string
  conversationTitle: () => string
  connectorUnavailable: () => string
  connectorEnabled: () => string
  connectorMigrated: () => string
  pluginInstruction: (name: string) => string
  pluginState: (state: PluginPreparation["state"]) => string
}

function useReferenceMessages(): ReferenceMessages {
  const connector = useTranslations("ConnectorMarket")
  const conversation = useTranslations("ConversationConnectors")
  const plugin = useTranslations("ComposerPlugins")
  const preparation = useTranslations("PluginPreparation")
  return {
    connectorPrompt: (name) => connector("referencePrompt", { name }),
    conversationTitle: () => conversation("newConversation"),
    connectorUnavailable: () => connector("unavailableCurrent"),
    connectorEnabled: () => connector("conversationEnabled"),
    connectorMigrated: () => connector("conversationMigrated"),
    pluginInstruction: (name) => plugin("usePrompt", { name }),
    pluginState: (state) => preparation(`state.${state}`),
  }
}

function useReferenceHandlers(input: {
  activeTabId: string | null
  pendingMigration: PendingMigration | null
  busyRef: { current: boolean }
  setBusyKey: (key: string | null) => void
  setPendingMigration: (value: PendingMigration | null) => void
  insertDraft: ReturnType<typeof useMarketDraft>
  messages: ReferenceMessages
}) {
  const reference = useCallback(
    (target: MarketReferenceTarget) =>
      runReference(buildRunReferenceInput(input, target, input.activeTabId)),
    [input]
  )
  const confirmMigration = useCallback(() => {
    const pending = input.pendingMigration
    if (!pending) return
    input.setPendingMigration(null)
    void runReference(
      buildRunReferenceInput(input, pending.target, pending.tabId, true)
    )
  }, [input])
  return { reference, confirmMigration }
}

function buildRunReferenceInput(
  runtime: Parameters<typeof useReferenceHandlers>[0],
  target: MarketReferenceTarget,
  tabId: string | null,
  confirmed = false
): RunReferenceInput {
  return {
    ...runtime.messages,
    target,
    tabId,
    confirmed,
    busyRef: runtime.busyRef,
    setBusyKey: runtime.setBusyKey,
    setPendingMigration: runtime.setPendingMigration,
    insertDraft: runtime.insertDraft,
  }
}

interface RunReferenceInput {
  target: MarketReferenceTarget
  tabId: string | null
  confirmed: boolean
  busyRef: { current: boolean }
  setBusyKey: (key: string | null) => void
  setPendingMigration: (value: PendingMigration | null) => void
  insertDraft: ReturnType<typeof useMarketDraft>
  connectorPrompt: (name: string) => string
  conversationTitle: () => string
  connectorUnavailable: () => string
  connectorEnabled: () => string
  connectorMigrated: () => string
  pluginInstruction: (name: string) => string
  pluginState: (state: PluginPreparation["state"]) => string
}

async function runReference(input: RunReferenceInput): Promise<void> {
  if (!input.tabId || input.busyRef.current) return
  const tab = findTab(input.tabId)
  if (!tab) return

  input.busyRef.current = true
  input.setBusyKey(marketReferenceKey(input.target))
  try {
    if (input.target.kind === "connector") {
      await referenceConnector(input, tab)
    } else if (
      input.target.kind === "market-item" &&
      input.target.item.packageType === "plugin"
    ) {
      await referencePlugin(
        input,
        tab.id,
        tab.agentType,
        tab.workingDir ?? null
      )
    } else {
      await referenceSkill(input, tab.id, tab.agentType, tab.workingDir ?? null)
    }
  } catch (cause) {
    toast.error(toErrorMessage(cause))
    console.error("[capability-market] reference to conversation failed", {
      target: marketReferenceKey(input.target),
      tabId: tab.id,
      error: toErrorMessage(cause),
      reason: cause instanceof Error ? cause.name : undefined,
    })
  } finally {
    input.busyRef.current = false
    input.setBusyKey(null)
  }
}

async function referenceSkill(
  input: RunReferenceInput,
  tabId: string,
  agentType: Parameters<typeof createSkillReference>[1]["agentType"],
  workspacePath: string | null
): Promise<void> {
  const target = toSkillTarget(input.target)
  const transport = getTransport()
  const reference = await createSkillReference(target, {
    tabId,
    agentType,
    workspacePath,
    transport,
  })
  await input.insertDraft(tabId, transport, () =>
    emitInsertReferenceToSession({ tabId, reference })
  )
}

async function referencePlugin(
  input: RunReferenceInput,
  tabId: string,
  agentType: Parameters<typeof createSkillReference>[1]["agentType"],
  workspacePath: string | null
): Promise<void> {
  if (input.target.kind !== "market-item") return
  const transport = getTransport()
  const result = await prepareMarketPluginReference(input.target.item, {
    tabId,
    agentType,
    workspacePath,
    transport,
    isCurrent: () => isCurrentTab(tabId) && getTransport() === transport,
    stateMessage: input.pluginState,
    instruction: input.pluginInstruction,
  })
  if (!result) return
  await input.insertDraft(tabId, transport, () =>
    emitInsertPluginReferenceToSession({
      tabId,
      plugin: result.plugin,
      instruction: result.instruction,
    })
  )
}

async function referenceConnector(
  input: RunReferenceInput,
  tab: NonNullable<ReturnType<typeof findTab>>
): Promise<void> {
  if (input.target.kind !== "connector") return
  const target = input.target
  const transport = getTransport()
  const current = await getConversationConnectors(
    tab.conversationId ?? null,
    tab.agentType
  )
  if (!isCurrentTab(tab.id) || getTransport() !== transport) return
  const choice = current.connectors.find((item) => item.id === target.id)
  if (!choice?.compatible)
    throw new Error(choice?.reason ?? input.connectorUnavailable())
  const migrationId = [...current.selected, target.id].find((id) =>
    current.connectors.some((item) => item.id === id && item.requires_migration)
  )
  if (migrationId && !input.confirmed) {
    input.setPendingMigration({ target, tabId: tab.id })
    return
  }
  await applyConnectorSelection(input, tab, { target, current, transport })
}

async function applyConnectorSelection(
  input: RunReferenceInput,
  tab: NonNullable<ReturnType<typeof findTab>>,
  selection: {
    target: Extract<MarketReferenceTarget, { kind: "connector" }>
    current: Awaited<ReturnType<typeof getConversationConnectors>>
    transport: Transport
  }
): Promise<void> {
  const { target, current, transport } = selection
  const prepared = await prepareConnectorConversation(
    tab.id,
    input.conversationTitle()
  )
  if (getTransport() !== transport) return
  const result = await setConversationConnectors({
    conversationId: prepared.id,
    revision: current.revision,
    selected: [...new Set([...current.selected, target.id])],
  })
  if (getTransport() !== transport) return
  prepared.bind()
  const inserted = await input.insertDraft(tab.id, transport, () =>
    emitAppendTextToSession({
      tabId: tab.id,
      text: input.connectorPrompt(target.label),
    })
  )
  if (!inserted) return
  toast.success(
    result.migrated.length
      ? input.connectorMigrated()
      : input.connectorEnabled()
  )
}

function findTab(tabId: string) {
  return useTabStore.getState().tabs.find((tab) => tab.id === tabId) ?? null
}

function isCurrentTab(tabId: string): boolean {
  return useTabStore.getState().activeTabId === tabId
}

function toSkillTarget(target: MarketReferenceTarget) {
  if (target.kind === "skill") return target
  if (target.kind !== "market-item")
    throw new Error("This capability cannot be inserted as a Skill reference")
  return {
    kind: "skill" as const,
    skillId: target.item.slug,
    label: target.item.displayName,
    scope: "global" as const,
    marketSkillId: target.item.id,
  }
}

export function marketItemReferenceTarget(
  item: SkillMarketV2Item
): MarketReferenceTarget {
  return { kind: "market-item", item }
}

export function installedConnectorReferenceTarget(
  id: string,
  label: string
): MarketReferenceTarget {
  return { kind: "connector", id, label }
}

export function useMarketConversationReference() {
  return useContext(ReferenceContext)
}

export function MarketReferenceButton({
  target,
  showLabel = false,
}: {
  target: MarketReferenceTarget
  showLabel?: boolean
}) {
  const market = useMarketConversationReference()
  const t = useTranslations("ConnectorMarket")
  if (!market) return null
  const label = t("useInConversation")
  return (
    <Button
      size={showLabel ? "sm" : "icon-sm"}
      variant={showLabel ? "outline" : "ghost"}
      className={showLabel ? undefined : "size-8 shrink-0"}
      aria-label={label}
      title={label}
      disabled={!market.activeTabId || market.busyKey !== null}
      onClick={() => void market.reference(target)}
    >
      <MessageCircle className="size-4" aria-hidden="true" />
      {showLabel ? label : null}
    </Button>
  )
}
