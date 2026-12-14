"use client"

import { Settings2 } from "lucide-react"
import { useTranslations } from "next-intl"

import { Switch } from "@/components/ui/switch"
import { SettingRow, SettingSection } from "@/components/settings/settings-ui"
import {
  USER_MEMORY_DOCUMENTS,
  type UserMemoryDraft,
} from "@/lib/user-memory-documents"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import type { AgentType } from "@/lib/types"

interface UserMemoryPolicyPanelProps {
  draft: UserMemoryDraft
  disabled: boolean
  onChange: (next: UserMemoryDraft) => void
}

export function UserMemoryPolicyPanel({
  draft,
  disabled,
  onChange,
}: UserMemoryPolicyPanelProps) {
  const t = useTranslations("UserMemorySettings")
  const childDisabled = disabled || !draft.enabled

  return (
    <SettingSection
      icon={Settings2}
      title={t("policy.title")}
      description={t("policy.description")}
    >
      <SettingRow
        title={t("policy.enabled")}
        description={t("policy.enabledDescription")}
      >
        <Switch
          id="user-memory-enabled"
          aria-label={t("policy.enabled")}
          checked={draft.enabled}
          disabled={disabled}
          onCheckedChange={(enabled) => onChange({ ...draft, enabled })}
        />
      </SettingRow>

      <SettingRow
        title={t("policy.agentWriteEnabled")}
        description={t("policy.agentWriteDescription")}
      >
        <Switch
          id="user-memory-agent-write"
          aria-label={t("policy.agentWriteEnabled")}
          checked={draft.agentWriteEnabled}
          disabled={childDisabled}
          onCheckedChange={(agentWriteEnabled) =>
            onChange({ ...draft, agentWriteEnabled })
          }
        />
      </SettingRow>

      <SettingRow
        title={t("policy.inheritToSubagents")}
        description={t("policy.inheritDescription")}
      >
        <Switch
          id="user-memory-subagent-inheritance"
          aria-label={t("policy.inheritToSubagents")}
          checked={draft.inheritToSubagents}
          disabled={childDisabled}
          onCheckedChange={(inheritToSubagents) =>
            onChange({ ...draft, inheritToSubagents })
          }
        />
      </SettingRow>
      <AccessControls
        draft={draft}
        disabled={childDisabled}
        onChange={onChange}
      />
    </SettingSection>
  )
}

function AccessControls({
  draft,
  disabled,
  onChange,
}: UserMemoryPolicyPanelProps) {
  const t = useTranslations("UserMemorySettings")
  const agents = Object.keys(draft.perAgent) as AgentType[]
  return (
    <details className="border-t py-3">
      <summary className="cursor-pointer text-sm font-medium">
        {t("policy.access")}
      </summary>
      <p className="mt-2 text-xs text-muted-foreground">{t("map.bot")}</p>
      <div className="mt-3 grid gap-x-6 gap-y-3 sm:grid-cols-2 lg:grid-cols-3">
        {USER_MEMORY_DOCUMENTS.map(({ id, labelKey }) => {
          const document = draft.documents[id]
          const label = t("policy.documentToggle", { document: t(labelKey) })
          return (
            <label
              key={id}
              className="flex items-center justify-between gap-2 text-sm"
            >
              {label}
              <Switch
                checked={document.enabled}
                disabled={disabled}
                aria-label={label}
                onCheckedChange={(enabled) =>
                  onChange({
                    ...draft,
                    documents: {
                      ...draft.documents,
                      [id]: { ...document, enabled },
                    },
                  })
                }
              />
            </label>
          )
        })}
      </div>
      <div className="mt-3 grid gap-x-6 gap-y-3 border-t pt-3 sm:grid-cols-2 lg:grid-cols-3">
        {agents.map((agent) => (
          <label
            key={agent}
            className="flex items-center justify-between gap-2 text-sm"
          >
            {getAgentDisplayName(agent)}
            <Switch
              disabled={disabled}
              checked={draft.perAgent[agent]}
              aria-label={t("policy.agentToggle", {
                agent: getAgentDisplayName(agent),
              })}
              onCheckedChange={(enabled) =>
                onChange({
                  ...draft,
                  perAgent: { ...draft.perAgent, [agent]: enabled },
                })
              }
            />
          </label>
        ))}
      </div>
    </details>
  )
}
