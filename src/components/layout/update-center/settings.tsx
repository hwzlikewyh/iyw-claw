import { useState } from "react"
import { useTranslations } from "next-intl"
import { toast } from "sonner"
import { Button } from "@/components/ui/button"
import { useBrandVisibility } from "@/lib/brand-visibility"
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
export function UpdateModes({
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
  const visible = useBrandVisibility()
  const extensions = visible("skills")
  const hint = (desktop && values.system !== "manual") || extensions
  return (
    <>
      {groups
        .filter((group) => (group === "system" ? desktop : extensions))
        .map((group) => (
          <label
            className="flex flex-wrap items-center justify-between gap-2 text-sm"
            key={group}
          >
            {t(`groups.${group}`)}
            <select
              className="h-8 max-w-full rounded-lg border bg-background px-2 text-[13px]"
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
      {hint && (
        <div className="space-y-2 rounded-lg bg-muted/60 p-3 text-[13px] leading-relaxed text-muted-foreground">
          {desktop && values.system === "auto" && <p>{t("autoHint")}</p>}
          {((desktop && values.system === "download") ||
            (extensions && values.extensions === "download")) && (
            <p>{t("downloadHint")}</p>
          )}
          {extensions && <p>{t("marketHint")}</p>}
        </div>
      )}
    </>
  )
}
export async function saveModes(
  { center, preferences, runCheck }: Omit<SettingsProps, "close">,
  values: Preferences
) {
  await center.controller.save(values, preferences)
  if (
    usesTauriUpdater() &&
    center.device?.appUpdate !== false &&
    preferences.system === "manual" &&
    values.system !== "manual"
  )
    void runCheck()
}
export function Settings({
  center,
  close,
  preferences,
  runCheck,
}: SettingsProps) {
  const t = useTranslations("UpdateCenter")
  const [initial, setInitial] = useState(preferences)
  const [values, setValues] = useState(initial)
  const [saving, setSaving] = useState(false)
  const desktop = usesTauriUpdater() && center.device?.appUpdate !== false
  const save = async () => {
    setSaving(true)
    try {
      await saveModes({ center, preferences: initial, runCheck }, values)
      close()
    } catch {
      setInitial(center.controller.snapshot().preferences ?? initial)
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
      <UpdateModes
        desktop={desktop}
        values={values}
        setValues={setValues}
        saving={saving}
      />
    </Layer>
  )
}
