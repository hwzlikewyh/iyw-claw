"use client"

import { useEffect, useState } from "react"
import { RefreshCw } from "lucide-react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import {
  SettingSection,
  SettingSectionBody,
} from "@/components/settings/settings-ui"
import { useUpdateCenter } from "@/components/layout/update-center/controller"
import {
  UpdateModes,
  saveModes,
} from "@/components/layout/update-center/settings"
import type { Preferences } from "@/components/layout/update-center/model"
import { Button } from "@/components/ui/button"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { checkAppUpdate, usesTauriUpdater } from "@/lib/updater"
import { detectPlatform } from "@/hooks/use-platform"

export function UpdateSettingsSection() {
  const visible = useBrandVisibility()
  if (!visible("updates") || (!usesTauriUpdater() && !visible("skills")))
    return null
  return <SettingsFields />
}

function useModeSettings() {
  const t = useTranslations("UpdateCenter")
  const center = useUpdateCenter(false)
  const { controller, preferences, device } = center
  const [loading, setLoading] = useState(true)
  const [saving, setSaving] = useState(false)
  const linux = usesTauriUpdater() && detectPlatform() === "linux"
  const desktop = usesTauriUpdater() && (device?.appUpdate ?? !linux)
  useEffect(() => {
    let current = true
    const refresh = () => void controller.loadPreferences()
    void controller.loadSettings(linux).finally(() => {
      if (current) setLoading(false)
    })
    window.addEventListener("focus", refresh)
    return () => {
      current = false
      window.removeEventListener("focus", refresh)
    }
  }, [controller, linux])
  const save = async (next: Preferences) => {
    if (saving || !preferences) return
    setSaving(true)
    try {
      const runCheck = async () => {
        try {
          await checkAppUpdate()
        } catch {
          toast.warning(t("checkFailed"))
        }
      }
      await saveModes({ center, preferences, runCheck }, next)
      if (
        (preferences.system === "manual" && next.system !== "manual") ||
        (preferences.extensions === "manual" && next.extensions !== "manual")
      )
        void controller.open()
    } catch {
      toast.error(t("prefError"))
    } finally {
      setSaving(false)
    }
  }
  const retry = () => void controller.loadSettings(linux)
  const busy = saving || center.checking || !!center.active
  return { desktop, loading, busy, preferences, save, retry }
}

function SettingsFields() {
  const t = useTranslations("UpdateCenter")
  const { desktop, loading, busy, preferences, save, retry } = useModeSettings()
  const visible = useBrandVisibility()
  if (!loading && !desktop && !visible("skills")) return null
  return (
    <SettingSection icon={RefreshCw} title={t("settings")}>
      <SettingSectionBody>
        {loading ? (
          <p className="text-sm text-muted-foreground" role="status">
            {t("checking")}
          </p>
        ) : preferences ? (
          <UpdateModes
            desktop={desktop}
            values={preferences}
            saving={busy}
            setValues={(next) => void save(next)}
          />
        ) : (
          <div className="flex items-center gap-2 text-sm" role="alert">
            {t("prefError")}
            <Button variant="outline" size="sm" onClick={retry}>
              {t("retry")}
            </Button>
          </div>
        )}
      </SettingSectionBody>
    </SettingSection>
  )
}
