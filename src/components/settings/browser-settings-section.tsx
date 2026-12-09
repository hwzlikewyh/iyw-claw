"use client"

import { useBrandVisibility } from "@/lib/brand-visibility"
import { Globe2 } from "lucide-react"
import { useState } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { Switch } from "@/components/ui/switch"
import {
  useBrowserVisibility,
  writeBrowserVisibility,
} from "@/hooks/use-browser-visibility"
import { toErrorMessage } from "@/lib/app-error"
import { SettingRow, SettingSection } from "./settings-ui"
import { BrowserEngineSettingsRows } from "./browser-engine-settings-rows"

async function saveNativeVisibility(view: string, visible: boolean) {
  const host = window as Window & {
    ipc?: { postMessage: (message: string) => void }
  }
  const ipc = host.ipc
  if (!ipc) throw new Error("Browser settings connection unavailable")
  await new Promise<void>((resolve, reject) => {
    const saved = (event: Event) => {
      cleanup()
      const result = (
        event as CustomEvent<{ saved: boolean; visible: boolean }>
      ).detail
      if (result.saved && result.visible === visible) resolve()
      else reject(new Error("Could not save browser visibility"))
    }
    const cleanup = () => {
      window.clearTimeout(timer)
      window.removeEventListener("gpui-browser-visibility-saved", saved)
    }
    const timer = window.setTimeout(() => {
      cleanup()
      reject(new Error("Browser settings timed out"))
    }, 5000)
    window.addEventListener("gpui-browser-visibility-saved", saved)
    try {
      ipc.postMessage(
        JSON.stringify({ view, action: "browserVisibility", visible })
      )
    } catch (error) {
      cleanup()
      reject(error)
    }
  })
}

export function BrowserSettingsSection({
  nativeView = null,
}: { nativeView?: string | null } = {}) {
  const t = useTranslations("GeneralSettings")
  const visible = useBrowserVisibility()
  const [saving, setSaving] = useState(false)

  if (!useBrandVisibility()("browser")) return null
  const saveVisibility = async (next: boolean) => {
    setSaving(true)
    try {
      if (nativeView) await saveNativeVisibility(nativeView, next)
      await writeBrowserVisibility(next)
    } catch (error) {
      console.error("[Browser] failed to save visibility preference", error)
      toast.error(t("browserSaveFailed", { message: toErrorMessage(error) }))
    } finally {
      setSaving(false)
    }
  }

  return (
    <SettingSection icon={Globe2} title={t("browserTitle")}>
      <SettingRow
        title={t("browserVisible")}
        description={t(
          nativeView ? "browserWebviewDescription" : "browserDescription"
        )}
      >
        <Switch
          checked={visible}
          disabled={saving}
          onCheckedChange={(next) => void saveVisibility(next)}
          aria-label={t("browserVisible")}
        />
      </SettingRow>
      {nativeView ? (
        <>
          <SettingRow
            title={t("browserActiveEngine")}
            description={t("browserWebviewDescription")}
          >
            <span className="text-xs text-muted-foreground" role="status">
              {t("browserEngineLight")}
            </span>
          </SettingRow>
          <SettingRow
            title={t("browserDataTitle")}
            description={t("browserWebviewData")}
          >
            <span className="text-xs text-muted-foreground">
              {t("browserDataPersistent")}
            </span>
          </SettingRow>
        </>
      ) : (
        <BrowserEngineSettingsRows />
      )}
    </SettingSection>
  )
}
