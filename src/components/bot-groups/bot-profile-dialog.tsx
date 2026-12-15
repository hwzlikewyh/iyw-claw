"use client"

import { BotAvatar, avatars } from "./bot-avatar"
import { BotModel } from "./bot-model"
import { useBotGroups } from "@/contexts/bot-groups-context"
import { useMemo, useState, type FormEvent } from "react"
import { BotStyleField, useBotStyle, PERSONA_LIMIT } from "./bot-style-field"
import { useTranslations } from "next-intl"
import { Button } from "@/components/ui/button"
import { AgentSelectorTabs } from "@/components/chat/agent-selector-tabs"
import { Input } from "@/components/ui/input"
import { Label } from "@/components/ui/label"
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog"
import { createBotProfile, updateBotProfile } from "@/lib/bot-group-api"
import { getAgentDisplayName } from "@/lib/agent-sdk-presentation"
import { toErrorMessage } from "@/lib/app-error"
import type {
  AcpAgentInfo,
  BotCapabilityCeiling,
  BotProfile,
} from "@/lib/types"

const FULL_BOT_CAPABILITIES: BotCapabilityCeiling = {
  hostRead: true,
  hostWrite: true,
  terminal: true,
  mcp: true,
}

interface BotProfileDialogProps {
  open: boolean
  profile?: BotProfile | null
  agents: AcpAgentInfo[]
  onOpenChange: (open: boolean) => void
  onSaved: (profile: BotProfile) => void
}

export function BotProfileDialog({
  open,
  profile,
  agents,
  onOpenChange,
  onSaved,
}: BotProfileDialogProps) {
  const t = useTranslations("BotGroups")
  const { requestDelete } = useBotGroups()
  const availableAgents = useMemo(
    () => agents.filter((agent) => agent.available && agent.enabled),
    [agents]
  )
  const [modelId, setModelId] = useState(profile?.modelId ?? "")
  const [avatar, setAvatar] = useState(
    () => profile?.avatar ?? Math.floor(Math.random() * avatars.length)
  )
  const [name, setName] = useState(profile?.name ?? "")
  const [description, setDescription] = useState(profile?.description ?? "")
  const { role, setRole, style, setStyle, persona, tooLong } = useBotStyle(
    profile?.persona ?? ""
  )
  const [chosenAgent, setAgentType] = useState<BotProfile["agentType"] | null>(
    profile?.agentType ?? null
  )
  const agentType = chosenAgent ?? availableAgents[0]?.agent_type ?? null
  const [enabled, setEnabled] = useState(profile?.enabled ?? true)
  const [capabilities, setCapabilities] = useState(
    profile?.capabilities ?? FULL_BOT_CAPABILITIES
  )
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)

  const save = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    if (!agentType || tooLong) return
    setSaving(true)
    setError(null)
    try {
      const saved = profile
        ? await updateBotProfile({
            id: profile.id,
            name,
            description,
            agentType,
            persona,
            modelId,
            avatar,
            enabled,
            capabilities,
          })
        : await createBotProfile({
            name,
            description,
            agentType,
            persona,
            modelId,
            avatar,
            capabilities,
          })
      onSaved(saved)
      onOpenChange(false)
    } catch (cause) {
      setError(toErrorMessage(cause))
    } finally {
      setSaving(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] min-w-0 overflow-y-auto sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t(profile ? "editBot" : "newBot")}</DialogTitle>
        </DialogHeader>
        <form className="space-y-4" onSubmit={save}>
          <fieldset>
            <legend className="mb-2 text-sm font-medium">{t("avatar")}</legend>
            <div className="flex flex-wrap gap-1">
              {avatars.map((face, index) => (
                <button
                  type="button"
                  key={face}
                  onClick={() => setAvatar(index)}
                  aria-label={face}
                  aria-pressed={avatar === index}
                  className="rounded-full p-0.5 hover:bg-muted aria-pressed:ring-2 aria-pressed:ring-primary"
                >
                  <BotAvatar index={index} className="size-7 text-lg" />
                </button>
              ))}
            </div>
          </fieldset>
          <div className="grid gap-2">
            <Label htmlFor="bot-name">{t("botName")}</Label>
            <Input
              id="bot-name"
              value={name}
              maxLength={48}
              onChange={(event) => setName(event.target.value)}
              required
            />
          </div>
          <BotStyleField style={style} setStyle={setStyle} tooLong={tooLong} />
          <fieldset className="grid min-w-0 gap-2">
            <legend className="mb-2 text-sm font-medium">{t("agent")}</legend>
            <AgentSelectorTabs
              agents={agents.filter((agent) => agent.enabled)}
              selected={agentType}
              disabled={saving}
              onSelect={(next) => {
                if (next !== agentType) setModelId("")
                setAgentType(next)
              }}
            />
            {agentType &&
              !availableAgents.some(
                (agent) => agent.agent_type === agentType
              ) && (
                <p className="text-xs text-muted-foreground">
                  {getAgentDisplayName(agentType)} · {t("agentUnavailable")}
                </p>
              )}
            <p className="text-xs text-muted-foreground">
              {availableAgents.length || profile
                ? t("agentSettingsNote")
                : t("noAgentsAvailable")}
            </p>
          </fieldset>
          {agentType && (
            <BotModel
              key={agentType}
              agent={agentType}
              value={modelId}
              onChange={setModelId}
            />
          )}
          <div className="grid gap-2">
            <Label htmlFor="bot-description">{t("description")}</Label>
            <Input
              id="bot-description"
              value={description}
              maxLength={500}
              onChange={(event) => setDescription(event.target.value)}
            />
          </div>
          <div className="grid gap-2">
            <Label htmlFor="bot-persona">{t("roleInstructions")}</Label>
            <textarea
              id="bot-persona"
              value={role}
              maxLength={PERSONA_LIMIT}
              rows={5}
              onChange={(event) => setRole(event.target.value)}
              className="w-full resize-y rounded-md border bg-background px-3 py-2 text-sm"
            />
          </div>
          <fieldset className="grid gap-2 rounded-md border p-3">
            <legend className="px-1 text-sm font-medium">
              {t("permissionCeiling")}
            </legend>
            <CapabilityToggle
              label={t("capabilities.hostRead")}
              checked={capabilities.hostRead}
              onChange={(hostRead) =>
                setCapabilities((current) => ({ ...current, hostRead }))
              }
            />
            <CapabilityToggle
              label={t("capabilities.hostWrite")}
              checked={capabilities.hostWrite}
              onChange={(hostWrite) =>
                setCapabilities((current) => ({ ...current, hostWrite }))
              }
            />
            <CapabilityToggle
              label={t("capabilities.terminal")}
              checked={capabilities.terminal}
              onChange={(terminal) =>
                setCapabilities((current) => ({ ...current, terminal }))
              }
            />
            <CapabilityToggle
              label={t("capabilities.mcp")}
              checked={capabilities.mcp}
              onChange={(mcp) =>
                setCapabilities((current) => ({ ...current, mcp }))
              }
            />
            <p className="text-xs text-muted-foreground">
              {t("permissionCeilingHint")}
            </p>
          </fieldset>
          {profile ? (
            <label className="flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                checked={enabled}
                onChange={(event) => setEnabled(event.target.checked)}
              />
              {t("botEnabled")}
            </label>
          ) : null}
          {error ? (
            <p role="alert" className="text-sm text-destructive">
              {error}
            </p>
          ) : null}
          <DialogFooter>
            {profile && (
              <Button
                type="button"
                variant="ghost"
                disabled={saving}
                className="text-destructive sm:mr-auto"
                onClick={() =>
                  requestDelete({
                    kind: "profile",
                    id: profile.id,
                    name: profile.name,
                  })
                }
              >
                {t("deleteBot")}
              </Button>
            )}
            <Button
              type="button"
              variant="outline"
              onClick={() => onOpenChange(false)}
            >
              {t("cancel")}
            </Button>
            <Button type="submit" disabled={saving || !agentType || tooLong}>
              {saving ? t("saving") : t("save")}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}

function CapabilityToggle({
  label,
  checked,
  onChange,
}: {
  label: string
  checked: boolean
  onChange: (checked: boolean) => void
}) {
  return (
    <label className="flex items-center gap-2 text-sm">
      <input
        type="checkbox"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
      {label}
    </label>
  )
}
