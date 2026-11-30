"use client"

import { useCallback, useEffect, useState } from "react"
import {
  Bell,
  Loader2,
  MonitorCog,
  RefreshCw,
  SlidersHorizontal,
  Sparkles,
} from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"

import { Button } from "@/components/ui/button"
import {
  getSystemRenderingSettings,
  getSkillAutoUpdateSettings,
  updateSkillAutoUpdateSettings,
  updateSystemRenderingSettings,
} from "@/lib/api"
import { isLocalDesktop } from "@/lib/platform"
import { usePlatform } from "@/hooks/use-platform"
import { relaunchApp } from "@/lib/updater"
import { toErrorMessage } from "@/lib/app-error"
import { AutostartSettingsSection } from "@/components/settings/autostart-settings-section"
import { SilentAutoUpdateSettings } from "@/components/settings/silent-auto-update-settings"
import { KeepAwakeSettings } from "@/components/settings/keep-awake-settings"
import { BrowserSettingsSection } from "@/components/settings/browser-settings-section"
import { ConversationTabSettings } from "./conversation-tab-settings"
import { DelegationSettingsSection } from "@/components/settings/delegation-settings"
import {
  getTaskCompletionNotificationEnabled,
  setTaskCompletionNotificationEnabled,
  subscribeTaskCompletionNotification,
} from "@/lib/notification-preferences"
import { Switch } from "@/components/ui/switch"
import {
  SettingRow,
  SettingSection,
  SettingsPageLayout,
  SettingsPageHeader,
} from "@/components/settings/settings-ui"

// Captured the first time the rendering section loads: represents the value
// the running webview process was launched with. Survives settings-shell
// remounts so the "Restart now" banner doesn't vanish if the user navigates
// away and back without restarting.
let processStartDisableHwAccel: boolean | null = null

export function GeneralSettings() {
  const t = useTranslations("GeneralSettings")
  const { isWindows } = usePlatform()

  // Rendering settings are a local Tauri preference (preferences.json). They
  // are only meaningful when the active transport is the local Tauri shell —
  // remote workspace windows route every API call to a remote web server,
  // which deliberately does not expose this endpoint.
  const localDesktop = isLocalDesktop()
  const [nativeBrowserView, setNativeBrowserView] = useState<string | null>(null)
  useEffect(() => {
    if ("ipc" in window)
      setNativeBrowserView(new URLSearchParams(window.location.search).get("nativePane"))
  }, [])
  const renderingSettingsLoadable = localDesktop
  const renderingSectionVisible = renderingSettingsLoadable && isWindows

  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState<string | null>(null)

  const [disableHwAccel, setDisableHwAccel] = useState(false)
  const [savingRendering, setSavingRendering] = useState(false)
  const [persistedDisableHwAccel, setPersistedDisableHwAccel] = useState(false)
  const [skillAutoUpdateEnabled, setSkillAutoUpdateEnabled] = useState(true)
  const [skillAutoUpdateLoading, setSkillAutoUpdateLoading] = useState(true)
  const [skillAutoUpdateSaving, setSkillAutoUpdateSaving] = useState(false)
  const [taskCompletionNotificationEnabled, setTaskCompletionNotification] =
    useState(true)
  const [processStartLoaded, setProcessStartLoaded] = useState(
    processStartDisableHwAccel !== null
  )
  const renderingDirty =
    processStartLoaded && persistedDisableHwAccel !== processStartDisableHwAccel

  const loadSettings = useCallback(async () => {
    setLoading(true)
    setLoadError(null)

    try {
      const [renderingSettings, skillSettings] = await Promise.all([
        renderingSettingsLoadable ? getSystemRenderingSettings() : null,
        getSkillAutoUpdateSettings(),
      ])

      if (renderingSettings) {
        const value = renderingSettings.disable_hardware_acceleration
        setDisableHwAccel(value)
        setPersistedDisableHwAccel(value)
        if (processStartDisableHwAccel === null) {
          processStartDisableHwAccel = value
          setProcessStartLoaded(true)
        }
      }
      setSkillAutoUpdateEnabled(skillSettings.enabled)
    } catch (err) {
      const message = toErrorMessage(err)
      setLoadError(message)
      console.error("[Settings] load general settings failed:", err)
    } finally {
      setLoading(false)
      setSkillAutoUpdateLoading(false)
    }
  }, [renderingSettingsLoadable])

  const saveSkillAutoUpdate = useCallback(
    async (next: boolean) => {
      const previous = skillAutoUpdateEnabled
      setSkillAutoUpdateEnabled(next)
      setSkillAutoUpdateSaving(true)
      try {
        const result = await updateSkillAutoUpdateSettings({ enabled: next })
        setSkillAutoUpdateEnabled(result.enabled)
      } catch (error) {
        setSkillAutoUpdateEnabled(previous)
        toast.error(
          t("skillAutoUpdateSaveFailed", { message: toErrorMessage(error) })
        )
      } finally {
        setSkillAutoUpdateSaving(false)
      }
    },
    [skillAutoUpdateEnabled, t]
  )

  useEffect(() => {
    loadSettings().catch((err) => {
      console.error("[Settings] load general settings failed:", err)
    })
  }, [loadSettings])

  useEffect(() => {
    const syncTaskCompletionNotification = () => {
      setTaskCompletionNotification(getTaskCompletionNotificationEnabled())
    }
    syncTaskCompletionNotification()
    return subscribeTaskCompletionNotification(syncTaskCompletionNotification)
  }, [])

  const saveRenderingSettings = useCallback(
    async (next: boolean, prev: boolean) => {
      setSavingRendering(true)
      try {
        const result = await updateSystemRenderingSettings({
          disable_hardware_acceleration: next,
        })
        setDisableHwAccel(result.disable_hardware_acceleration)
        setPersistedDisableHwAccel(result.disable_hardware_acceleration)
      } catch (err) {
        setDisableHwAccel(prev)
        const message = toErrorMessage(err)
        toast.error(t("renderingSaveFailed", { message }))
      } finally {
        setSavingRendering(false)
      }
    },
    [t]
  )

  const restartNow = useCallback(async () => {
    try {
      await relaunchApp()
    } catch (err) {
      const message = toErrorMessage(err)
      toast.error(t("restartFailed", { message }))
    }
  }, [t])

  if (loading) {
    return (
      <div className="h-full flex items-center justify-center text-sm text-muted-foreground gap-2">
        <Loader2 className="h-4 w-4 animate-spin" />
        {t("loading")}
      </div>
    )
  }

  return (
    <SettingsPageLayout>
      <SettingsPageHeader
        icon={SlidersHorizontal}
        title={t("sectionTitle")}
        description={t("sectionDescription")}
      />

      <SettingSection
        icon={Sparkles}
        title={t("skillAutoUpdateTitle")}
        description={t("skillAutoUpdateDescription")}
      >
        <SettingRow
          title={t("skillAutoUpdateLabel")}
          description={t("skillAutoUpdateHint")}
        >
          <Switch
            checked={skillAutoUpdateEnabled}
            disabled={skillAutoUpdateLoading || skillAutoUpdateSaving}
            onCheckedChange={(checked) => void saveSkillAutoUpdate(checked)}
            aria-label={t("skillAutoUpdateLabel")}
          />
        </SettingRow>
      </SettingSection>

      <ConversationTabSettings />

      <SettingSection
        icon={Bell}
        title={t("notificationTitle")}
        description={t("notificationDescription")}
      >
        <SettingRow
          title={t("taskCompletionNotificationLabel")}
          description={t("taskCompletionNotificationHint")}
        >
          <Switch
            checked={taskCompletionNotificationEnabled}
            onCheckedChange={(checked) => {
              setTaskCompletionNotification(checked)
              setTaskCompletionNotificationEnabled(checked)
            }}
            aria-label={t("taskCompletionNotificationLabel")}
          />
        </SettingRow>
      </SettingSection>

      {loadError && (
        <div className="rounded-md border border-red-500/30 bg-red-500/5 px-3 py-2 text-xs text-red-400">
          {t("loadFailed", { message: loadError })}
        </div>
      )}

      {localDesktop && <AutostartSettingsSection />}
      {localDesktop && <KeepAwakeSettings />}
      {localDesktop && <SilentAutoUpdateSettings />}
      {(localDesktop || nativeBrowserView) && (
        <BrowserSettingsSection nativeView={nativeBrowserView} />
      )}

      {renderingSectionVisible && (
        <section className="overflow-hidden rounded-xl border bg-card">
          <div className="border-b px-4 py-3">
            <div className="flex items-center gap-2">
              <MonitorCog className="h-4 w-4 text-muted-foreground" />
              <h2 className="text-sm font-semibold">{t("renderingTitle")}</h2>
            </div>
          </div>
          <div className="space-y-4 p-4">
            <p className="text-xs text-muted-foreground leading-5">
              {t("renderingDescription")}
            </p>
            <label className="inline-flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                checked={disableHwAccel}
                disabled={savingRendering}
                onChange={(event) => {
                  const next = event.target.checked
                  const prev = disableHwAccel
                  setDisableHwAccel(next)
                  saveRenderingSettings(next, prev)
                }}
              />
              {t("disableHardwareAcceleration")}
            </label>
            {renderingDirty && (
              <div className="flex items-center justify-between gap-3 rounded-md border bg-muted/20 px-3 py-2 text-xs">
                <span className="text-muted-foreground">
                  {t("restartRequired")}
                </span>
                <Button
                  size="sm"
                  onClick={restartNow}
                  disabled={savingRendering}
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                  {t("restartNow")}
                </Button>
              </div>
            )}
          </div>
        </section>
      )}

      <DelegationSettingsSection />
    </SettingsPageLayout>
  )
}
