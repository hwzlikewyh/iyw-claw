"use client"

import { useEffect, useMemo, useRef, useState } from "react"
import { useTranslations } from "next-intl"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { findBotTopic } from "./bot-target-picker"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import type { RichComposerHandle } from "@/components/chat/composer/rich-composer"
import {
  useReferenceSearch,
  type ReferenceGroupLabels,
} from "@/components/chat/composer/use-reference-search"
import { docToPromptBlocks } from "@/components/chat/composer/to-prompt-blocks"
import type { MentionUiLabels } from "@/components/chat/composer/suggestion/types"
import { effectiveSelections, snapshotLabels } from "./agent-config-section"
import { automaticAgentMode } from "./automatic-agent-mode"
import { useComposerInvocations } from "./composer-invocations"
import { useAgentOptions } from "./use-agent-options"
import { automationComputeNextRun } from "@/lib/api"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import { reconcileModelConfigValues } from "@/lib/gateway-model-catalog"
import type {
  AgentType,
  Automation,
  AutomationDraft,
  PromptInputBlock,
} from "@/lib/types"

export interface AutomationEditorProps {
  /** The automation being edited, a template-seeded draft, or `null` for a
   *  blank create. Every field the editor reads is shared by `Automation` and
   *  `AutomationDraft`, so the `??` init chains seed from either. */
  automation: Automation | AutomationDraft | null
  onSubmit: (draft: AutomationDraft) => Promise<void>
  onCancel: () => void
  /** When present (the create-from-gallery flow), renders a "← Templates" link
   *  back to the picker. */
  onBackToTemplates?: () => void
}

function detectTimezone(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC"
  } catch {
    return "UTC"
  }
}

export function useAutomationEditor({
  automation,
  onSubmit,
}: Pick<AutomationEditorProps, "automation" | "onSubmit">) {
  const t = useTranslations("Automations")
  // The @-mention panel chrome reuses the chat composer's existing keys.
  const tComposer = useTranslations("Folder.chat.messageInput")
  const folders = useAppWorkspaceStore((s) => s.folders)

  const [name, setName] = useState(automation?.name ?? "")
  const [agentType, setAgentType] = useState<AgentType>(
    automation?.agent_type ?? "claude_code"
  )
  // Mirrors the composer's plain text for live validation; the authoritative
  // value is read from the editor ref at submit (so a prefilled edit validates
  // even before the user types — defaultText applies without firing onChange).
  const [botTarget, setBotTarget] = useState(automation?.config?.bot_target)
  const catalog = useBotGroups()
  const group = findBotTopic(catalog.groups, botTarget)
  const member = group?.members.find(
    (member) => member.bot.enabled && member.bot.id === botTarget?.botId
  )
  const bot = member?.bot
  const targetInvalid = botTarget
    ? !bot || !catalog.enabled || !!catalog.error
    : false
  const [prompt, setPrompt] = useState(automation?.config?.display_text ?? "")
  const [folderId, setFolderId] = useState<number | null>(
    automation?.root_folder_id ?? null
  )
  const [cron, setCron] = useState(automation?.cron ?? "0 9 * * 1-5")
  // Detected from this device once and shown read-only (Codex-style — no manual
  // override). Still feeds the next-run preview and the cron builder.
  const [timezone] = useState(automation?.timezone ?? detectTimezone())
  const [configValues, setConfigValues] = useState<Record<string, string>>(
    automation?.config?.config_values ?? {}
  )
  const [error, setError] = useState<string | null>(null)
  const [notificationChannelId, setNotificationChannelId] = useState<
    number | null
  >(automation?.config?.notification_channel_id ?? null)
  const [saving, setSaving] = useState(false)
  const [nextRun, setNextRun] = useState<string | null>(null)

  const editorRef = useRef<RichComposerHandle>(null)
  // True once the user explicitly picks an agent. A system fallback (saved agent
  // unavailable on this device) updates the displayed type via onFallback but
  // leaves this false, so submit can persist the original agent instead of
  // silently swapping it (see the submit handler).
  const userChoseAgentRef = useRef(false)

  const folderPath = useMemo(
    () =>
      botTarget
        ? (member?.workspace?.path ?? group?.folderPath ?? null)
        : (folders.find((f) => f.id === folderId)?.path ?? null),
    [botTarget, group, member, folders, folderId]
  )

  // A folder is selected but its path has not resolved yet (the folder list is
  // still hydrating, or the folder was removed). Keep saving disabled until the
  // editor's folder-scoped references and skills point at a concrete path.
  const folderPathResolving = folderId != null && folderPath == null

  const referenceGroupLabels = useMemo<ReferenceGroupLabels>(
    () => ({
      file: tComposer("mentionGroupFile"),
      agent: tComposer("mentionGroupAgent"),
      session: tComposer("mentionGroupSession"),
      skill: tComposer("mentionGroupSkill"),
      artifact: tComposer("mentionGroupArtifact"),
    }),
    [tComposer]
  )
  const mentionUiLabels = useMemo<MentionUiLabels>(
    () => ({
      empty: tComposer("mentionEmpty"),
      loading: tComposer("mentionLoading"),
      listbox: tComposer("mentionListLabel"),
      more: tComposer("mentionMore"),
      count: (count: number) => tComposer("mentionCount", { count }),
    }),
    [tComposer]
  )
  // Live data sources for the @ panel (files/agents/sessions). All
  // transport-only — no live ACP session needed; just the folder path.
  const referenceSearch = useReferenceSearch({
    defaultPath: folderPath,
    enabled: true,
    labels: referenceGroupLabels,
  })

  // The product-owned catalog feeds the config selectors and any fixed slash
  // commands. `$` Codex skills load separately from the filesystem.
  const effectiveAgent = bot?.agentType ?? agentType
  const agentOptions = useAgentOptions(effectiveAgent, folderPath, configValues)
  const invocations = useComposerInvocations({
    editorRef,
    agentType: effectiveAgent,
    folderPath,
    availableCommands: agentOptions.snapshot?.available_commands ?? [],
  })

  useEffect(() => {
    if (botTarget || !agentOptions.authoritative) return
    setConfigValues((current) =>
      reconcileModelConfigValues(agentOptions.snapshot, current)
    )
  }, [agentOptions.authoritative, agentOptions.snapshot, botTarget])

  // Authoritative "next run" preview — same backend evaluator the scheduler
  // uses, so the previewed time can never diverge from the actual fire.
  useEffect(() => {
    if (!cron.trim()) {
      setNextRun(null)
      return
    }
    let cancelled = false
    const handle = setTimeout(() => {
      automationComputeNextRun(cron.trim(), timezone)
        .then((r) => {
          if (!cancelled) setNextRun(r)
        })
        .catch(() => {
          if (!cancelled) setNextRun(null)
        })
    }, 300)
    return () => {
      cancelled = true
      clearTimeout(handle)
    }
  }, [cron, timezone])

  const submit = async () => {
    setError(null)
    const editor = editorRef.current?.getEditor()
    const displayText = (editorRef.current?.getText() ?? prompt).trim()
    if (!name.trim()) return setError(t("errorName"))
    if (!displayText) return setError(t("errorPrompt"))
    if (!cron.trim()) return setError(t("errorCron"))
    // The Save button is disabled while the selected folder path resolves; this
    // is a race-safety net for a submit triggered during that transition.
    if (targetInvalid || (!botTarget && folderPathResolving)) return

    const blocks: PromptInputBlock[] = editor
      ? docToPromptBlocks(editor)
      : [{ type: "text", text: displayText }]

    const common = {
      name: name.trim(),
      enabled: automation?.enabled ?? true,
      trigger_kind: "schedule",
      cron: cron.trim(),
      timezone,
      isolation: "shared_in_root",
      branch: null,
      is_remote_branch: false,
    } as const
    const promptConfig = {
      prompt_blocks: blocks,
      display_text: displayText,
      notification_channel_id: notificationChannelId,
    }
    setSaving(true)
    try {
      if (botTarget && bot) {
        await onSubmit({
          ...common,
          agent_type: bot.agentType,
          root_folder_id: null,
          config: {
            ...promptConfig,
            bot_target: botTarget,
            config_values: {},
            mode_id: null,
          },
        })
        return
      }
      // Resolve the local catalog and pin exactly what the inline config bar
      // shows. An untouched selector displays the catalog's current value (no
      // "inherit" here), so persist it instead of a future default.
      const snapshot = await agentOptions.ensure()
      const reconciledConfigValues = agentOptions.authoritative
        ? reconcileModelConfigValues(snapshot, configValues)
        : configValues
      const { config_values } = effectiveSelections(
        snapshot,
        null,
        reconciledConfigValues
      )
      // Capture friendly labels for the chosen agent/folder/mode/options so the
      // detail page renders names, not raw value ids — and keeps doing so if the
      // agent is later uninstalled or the folder removed.
      const folderName = folders.find((f) => f.id === folderId)?.name
      // If the saved agent is unavailable on this device, AgentSelector shows a
      // substitute via onFallback. That swap is display-only: persisting it would
      // silently change the automation's agent (and invalidate its per-agent
      // config) when the user only meant to edit, say, the name or schedule. So
      // unless the user explicitly chose another agent, keep the original agent
      // and its saved config — while still applying prompt/name/schedule edits.
      const fellBackToSubstitute =
        !userChoseAgentRef.current &&
        !!automation &&
        !automation.config?.bot_target &&
        automation.agent_type !== agentType
      const persistedAgentType = fellBackToSubstitute
        ? automation.agent_type
        : agentType
      const automaticMode = automaticAgentMode(
        persistedAgentType,
        automation?.agent_type === persistedAgentType
          ? automation.config?.mode_id
          : null
      )
      const label_snapshot = {
        agent_label: getAgentDisplayName(agentType),
        ...(folderName ? { folder_label: folderName } : {}),
        ...snapshotLabels(snapshot, automaticMode?.id ?? null, config_values),
        ...(automaticMode ? { mode_label: automaticMode.name } : {}),
      }

      const draft: AutomationDraft = {
        ...common,
        agent_type: persistedAgentType,
        root_folder_id: folderId,
        config: fellBackToSubstitute
          ? {
              ...promptConfig,
              mode_id: automaticMode?.id ?? null,
              config_values: automation.config?.config_values ?? {},
              label_snapshot: {
                ...(automation.config?.label_snapshot ?? label_snapshot),
                mode_label: automaticMode?.name,
              },
            }
          : {
              ...promptConfig,
              mode_id: automaticMode?.id ?? null,
              config_values,
              label_snapshot,
            },
      }
      await onSubmit(draft)
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e))
    } finally {
      setSaving(false)
    }
  }

  return {
    botTarget,
    targetInvalid,
    setBotTarget,
    t,
    name,
    setName,
    agentType,
    setAgentType,
    prompt,
    setPrompt,
    folderId,
    setFolderId,
    cron,
    setCron,
    timezone,
    configValues,
    setConfigValues,
    notificationChannelId,
    setNotificationChannelId,
    error,
    saving,
    nextRun,
    editorRef,
    userChoseAgentRef,
    folderPathResolving,
    referenceGroupLabels,
    mentionUiLabels,
    referenceSearch,
    agentOptions,
    invocations,
    folders,
    submit,
  }
}
