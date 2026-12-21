"use client"

import { useState } from "react"
import { MemoryFeedbackContext } from "./user-memory-evidence"
import { UserMemoryClearDialog } from "./user-memory-clear-dialog"
import { CloudMemoryProvider, CloudSummary } from "./user-memory-cloud"
import { RecentWork } from "./user-memory-recent-work"
import { Brain, Loader2, RefreshCw, Save } from "lucide-react"
import { useTranslations } from "next-intl"

import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import {
  SettingsPageHeader,
  SettingsPageLayout,
} from "@/components/settings/settings-ui"
import type { UserMemorySettingsSnapshot } from "@/lib/user-memory-documents"
import { UserMemoryDiagnosticsPanel } from "./user-memory-diagnostics"
import { UserMemoryDocumentEditor } from "./user-memory-document-editor"
import { UserMemoryPolicyPanel } from "./user-memory-policy-panel"
import { useUserMemorySettingsState } from "./use-user-memory-settings"
import { UserMemorySemanticPanel } from "./user-memory-semantic-panel"
import { UserMemoryLearningPanel } from "./user-memory-learning-panel"
import { UserMemoryMaintenancePanel } from "./user-memory-maintenance-panel"
import { UserMemoryAuthorityPanel } from "./user-memory-authority-panel"
import { UserMemoryReconciliationPanel } from "./user-memory-reconciliation"
import { UserMemoryGovernancePanel } from "./user-memory-governance-panel"
import { UserMemoryEffectivenessPanel } from "./user-memory-effectiveness"

type MemoryHealth = {
  availabilityDown: boolean
  companionDown: boolean
  activityDown: boolean
  healthy: boolean
  detail: string | null
}

function memoryHealth(settings: UserMemorySettingsSnapshot): MemoryHealth {
  const availabilityDown =
    !!settings.availability && !settings.availability.available
  const companionDown =
    !!settings.companionHealth && settings.companionHealth.status !== "ready"
  const activityDown =
    !!settings.candidateDiagnostic && !settings.candidateDiagnostic.available
  const detail = availabilityDown
    ? settings.availability?.detail
    : companionDown
      ? settings.companionHealth?.detail
      : activityDown
        ? settings.candidateDiagnostic?.detail
        : null
  return {
    availabilityDown,
    companionDown,
    activityDown,
    healthy: !availabilityDown && !companionDown && !activityDown,
    detail: detail ?? null,
  }
}

function LoadingMemorySettings() {
  const t = useTranslations("UserMemorySettings")
  return (
    <div
      aria-busy="true"
      className="flex h-full items-center justify-center gap-2 text-sm text-muted-foreground"
    >
      <Loader2 className="h-4 w-4 animate-spin" />
      {t("loading")}
    </div>
  )
}

function UnavailableMemorySettings({ error, reload }: ErrorStateProps) {
  const t = useTranslations("UserMemorySettings")
  return (
    <div className="flex h-full flex-col items-center justify-center-safe gap-3 overflow-y-auto p-4 text-sm">
      {error && <ErrorNotice message={error} centered />}
      <Button size="sm" variant="outline" onClick={reload}>
        <RefreshCw className="h-3.5 w-3.5" />
        {t("reload")}
      </Button>
      <div className="w-full max-w-3xl">
        <UserMemoryReconciliationPanel onUpdated={reload} />
      </div>
    </div>
  )
}

type ErrorStateProps = { error: string | null; reload: () => void }

function ErrorNotice({
  message,
  centered = false,
}: {
  message: string
  centered?: boolean
}) {
  return (
    <div
      role="alert"
      className={`rounded-md border border-red-500/30 bg-red-500/5 px-3 py-2 text-xs text-red-400 ${
        centered ? "max-w-lg text-center" : ""
      }`}
    >
      {message}
    </div>
  )
}

function MemoryStatusBadges({
  settings,
  health,
}: {
  settings: UserMemorySettingsSnapshot
  health: MemoryHealth
}) {
  const t = useTranslations("UserMemorySettings")
  if (health.availabilityDown)
    return <StatusBadge text={t("status.unavailable")} />
  if (health.companionDown) {
    return <StatusBadge text={t("status.companionUnavailable")} />
  }
  if (health.activityDown) {
    return <StatusBadge text={t("status.candidateUnavailable")} />
  }
  if (!settings.enabled)
    return <Badge variant="outline">{t("status.disabled")}</Badge>
  return <Badge variant="outline">{t("status.active")}</Badge>
}

function StatusBadge({ text }: { text: string }) {
  return (
    <Badge variant="destructive" className="text-[11px]">
      {text}
    </Badge>
  )
}

function HeaderActions({ state, health }: LoadedProps) {
  const t = useTranslations("UserMemorySettings")
  return (
    <div className="flex flex-wrap items-center gap-2">
      <MemoryStatusBadges settings={state.settings} health={health} />
      <Button
        size="sm"
        variant="outline"
        onClick={state.reload}
        disabled={state.saving}
      >
        <RefreshCw className="h-3.5 w-3.5" />
        {t("reload")}
      </Button>
      <Button
        size="sm"
        onClick={() => void state.save()}
        disabled={!state.dirty || state.saving}
      >
        {state.saving ? (
          <Loader2 className="h-3.5 w-3.5 animate-spin" />
        ) : (
          <Save className="h-3.5 w-3.5" />
        )}
        {state.saving ? t("saving") : t("save")}
      </Button>
    </div>
  )
}

type LoadedState = ReturnType<typeof useUserMemorySettingsState> & {
  settings: UserMemorySettingsSnapshot
  draft: NonNullable<ReturnType<typeof useUserMemorySettingsState>["draft"]>
}
type LoadedProps = { state: LoadedState; health: MemoryHealth }

function LoadedMemorySettings({ state, health }: LoadedProps) {
  const [advanced, showAdvanced] = useState(false)
  const [version, refresh] = useState(0)
  const update = () => {
    if (!state.dirty) void state.load()
  }
  const t = useTranslations("UserMemorySettings")
  return (
    <SettingsPageLayout>
      <SettingsPageHeader
        icon={Brain}
        title={t("title")}
        description={t("description")}
        action={<HeaderActions state={state} health={health} />}
      />
      <CloudSummary onRestoreRequired={state.reload} />
      {!health.healthy && (
        <ErrorNotice message={health.detail ?? t("status.unavailable")} />
      )}
      {state.error && <ErrorNotice message={state.error} />}
      {state.staleRunningSessions > 0 && (
        <p role="status" className="text-sm text-muted-foreground">
          {t("status.newConversationRequired", {
            count: state.staleRunningSessions,
          })}
        </p>
      )}
      <div className="grid grid-cols-1 gap-x-5 md:grid-cols-2">
        <RecentWork />
        <UserMemoryEffectivenessPanel key={version} />
      </div>
      <MemoryFeedbackContext.Provider
        value={{
          version,
          refresh: () => refresh((v) => v + 1),
          reload: update,
        }}
      >
        <UserMemoryDocumentEditor
          activeDocumentId={state.activeDocumentId}
          settings={state.settings}
          draft={state.draft}
          markerProtected={state.markerProtected}
          dirty={state.dirty}
          saving={state.saving}
          onDocumentChange={state.setActiveDocumentId}
          onDraftChange={state.setDraft}
          onEntryUpdated={() => void state.load()}
        />
      </MemoryFeedbackContext.Provider>
      <UserMemoryPolicyPanel
        draft={state.draft}
        disabled={state.saving}
        onChange={state.setDraft}
      />
      <details
        className="group border-b"
        onToggle={(event) => {
          if (event.currentTarget.open) showAdvanced(true)
        }}
      >
        <summary className="cursor-pointer py-4 text-sm font-medium">
          {t("overview.advanced")}
        </summary>
        {advanced && (
          <>
            <UserMemoryDiagnosticsPanel
              settings={state.settings}
              busy={state.saving}
              onMemoryChanged={update}
            />
            <UserMemorySemanticPanel />
            <UserMemoryAuthorityPanel
              disabled={state.dirty || state.saving}
              onUpdated={update}
            />
            <UserMemoryLearningPanel onUpdated={update} />
            <UserMemoryReconciliationPanel onUpdated={update} />
            <UserMemoryGovernancePanel
              disabled={state.dirty || state.saving}
              onUpdated={update}
            />
            <UserMemoryMaintenancePanel onUpdated={update} />
            <UserMemoryClearDialog
              disabled={state.saving || state.dirty}
              onUpdated={update}
            />
          </>
        )}
      </details>
    </SettingsPageLayout>
  )
}

export function UserMemorySettings() {
  return (
    <CloudMemoryProvider>
      <AccountSettings />
    </CloudMemoryProvider>
  )
}

function AccountSettings() {
  const state = useUserMemorySettingsState()
  if (state.loading) return <LoadingMemorySettings />
  if (state.restoreRequired) {
    return <UnavailableMemorySettings error={null} reload={state.reload} />
  }
  if (!state.settings || !state.draft) {
    return (
      <>
        <CloudSummary onRestoreRequired={state.reload} />
        <UnavailableMemorySettings error={state.error} reload={state.reload} />
      </>
    )
  }
  const loaded = { ...state, settings: state.settings, draft: state.draft }
  return (
    <LoadedMemorySettings
      state={loaded}
      health={memoryHealth(state.settings)}
    />
  )
}
