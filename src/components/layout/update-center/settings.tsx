import { useState } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import { usesTauriUpdater } from "@/lib/updater"
import type { Mode, Preferences } from "./model"
import type { CenterState } from "./controller"
import { Choices, Layer, groups } from "./dialogs"

interface SettingsProps {
  center: CenterState
  runCheck: () => Promise<void>
  close: () => void
  preferences: Preferences
}
function ModeFields({
  desktop,
  values,
  setValues,
  saving,
}: {
  desktop: boolean
  values: Preferences
  setValues: (value: Preferences) => void
  saving: boolean
}) {
  const t = useTranslations("UpdateCenter")
  return (
    <>
      {groups
        .filter((group) => desktop || group === "extensions")
        .map((group) => (
          <label
            className="flex items-center justify-between gap-4 text-sm"
            key={group}
          >
            {t(`groups.${group}`)}
            <select
              className="h-8 rounded-lg border bg-background px-2 text-[13px]"
              value={values[group]}
              disabled={saving}
              onChange={(event) =>
                setValues({ ...values, [group]: event.target.value as Mode })
              }
            >
              {(["auto", "download", "manual"] as const).map((mode) => (
                <option key={mode} value={mode}>
                  {t(`mode.${mode}`)}
                </option>
              ))}
            </select>
          </label>
        ))}
    </>
  )
}
export function Settings({
  center,
  close,
  preferences,
  runCheck,
}: SettingsProps) {
  const t = useTranslations("UpdateCenter")
  const [values, setValues] = useState(preferences)
  const [saving, setSaving] = useState(false)
  const desktop = usesTauriUpdater() && center.device?.appUpdate !== false
  const save = async () => {
    setSaving(true)
    try {
      await center.controller.save(values)
      if (
        desktop &&
        preferences.system === "manual" &&
        values.system !== "manual"
      )
        void runCheck()
      close()
    } catch {
      toast.error(t("prefError"))
      setSaving(false)
    }
  }
  return (
    <Layer
      close={close}
      title={t("settings")}
      actions={
        <Choices>
          <Button
            className="rounded-lg"
            onClick={() => void save()}
            disabled={saving}
          >
            {t("save")}
          </Button>
        </Choices>
      }
    >
      <ModeFields
        desktop={desktop}
        values={values}
        setValues={setValues}
        saving={saving}
      />
      <div className="space-y-2 rounded-lg bg-muted/60 p-3 text-[13px] leading-relaxed text-muted-foreground">
        {desktop && values.system === "auto" && <p>{t("autoHint")}</p>}
        {Object.values(values).includes("download") && (
          <p>{t("downloadHint")}</p>
        )}
        <p>{t("marketHint")}</p>
      </div>
    </Layer>
  )
}
