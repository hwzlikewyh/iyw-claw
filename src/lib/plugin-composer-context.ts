import { create } from "zustand"
import type { PluginPanelChoice } from "./plugin-panel"
import {
  parsePluginPromptInstruction,
  pluginPromptInstruction,
} from "./plugin-prompt"
import type { PromptDraft } from "./types"

export type SelectedPlugin = PluginPanelChoice & {
  skillIds?: readonly string[]
  deferred?: boolean
}
interface PluginComposerContext {
  preparedConversationId?: number
  plugins?: SelectedPlugin[]
  selected?: SelectedPlugin
}

export const usePluginComposerContext = create<{
  entries: Record<string, PluginComposerContext>
}>(() => ({ entries: {} }))

function update(tabId: string, patch: Partial<PluginComposerContext>) {
  usePluginComposerContext.setState(({ entries }) => ({
    entries: { ...entries, [tabId]: { ...entries[tabId], ...patch } },
  }))
}

export function preparePluginDraft(tabId: string, conversationId: number) {
  update(tabId, { preparedConversationId: conversationId })
}

export function selectComposerPlugin(tabId: string, selected: SelectedPlugin) {
  setPlugin(tabId, selected, false)
}

export function deferComposerPlugin(tabId: string, selected: SelectedPlugin) {
  setPlugin(tabId, selected, true)
}

function setPlugin(tabId: string, selected: SelectedPlugin, deferred: boolean) {
  const entry = usePluginComposerContext.getState().entries[tabId]
  const plugins = entry?.plugins ?? (entry?.selected ? [entry.selected] : [])
  const previous = plugins.find((p) => p.pluginId === selected.pluginId)
  const next = {
    ...selected,
    deferred,
    skillIds:
      selected.skillIds ??
      (previous?.version === selected.version ? previous.skillIds : undefined),
  }
  update(tabId, {
    selected: next,
    plugins: previous
      ? plugins.map((p) => (p === previous ? next : p))
      : [...plugins, next],
  })
}

export function clearComposerPlugin(tabId: string, pluginId?: string) {
  const plugins = usePluginComposerContext.getState().entries[tabId]?.plugins
  const remaining = pluginId
    ? plugins?.filter((p) => p.pluginId !== pluginId)
    : []
  update(tabId, {
    plugins: remaining,
    selected: remaining?.[remaining.length - 1],
  })
}

export function clearPluginComposerContext(tabId?: string) {
  if (!tabId) return usePluginComposerContext.setState({ entries: {} })
  const entries = { ...usePluginComposerContext.getState().entries }
  delete entries[tabId]
  usePluginComposerContext.setState({ entries })
}

export function pluginDraftVisible(input: {
  tabId: string
  conversationId: number | null
  sent: boolean
  hasTurns: boolean
}) {
  const id =
    usePluginComposerContext.getState().entries[input.tabId]
      ?.preparedConversationId
  return (
    id != null && id === input.conversationId && !input.sent && !input.hasTurns
  )
}

export function pluginPrompt(
  tabId: string | null | undefined,
  draft: PromptDraft,
  prefix?: "$" | "/"
): PromptDraft {
  const plugins = tabId
    ? usePluginComposerContext.getState().entries[tabId]?.plugins
    : undefined
  if (!plugins?.length) return draft
  const blocks = [...draft.blocks]
  while (blocks[0]?.type === "text") {
    const previous = parsePluginPromptInstruction(blocks[0].text)
    if (!previous) break
    if (previous.remainder)
      blocks[0] = { type: "text", text: previous.remainder }
    else blocks.shift()
  }
  return {
    ...draft,
    blocks: [
      ...plugins.map((p) => ({
        type: "text" as const,
        text: pluginPromptInstruction(p, prefix),
      })),
      ...blocks,
    ],
  }
}
