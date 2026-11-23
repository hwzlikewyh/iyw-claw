import {
  LANGUAGE_SETTINGS_STORAGE_KEY,
  normalizeLanguageSettings,
} from "@/lib/i18n"
import type { SystemLanguageSettings } from "@/lib/types"

export function readLocalLanguageSettings(): SystemLanguageSettings {
  try {
    const value = window.localStorage.getItem(LANGUAGE_SETTINGS_STORAGE_KEY)
    return normalizeLanguageSettings(value ? JSON.parse(value) : null)
  } catch {
    return normalizeLanguageSettings(null)
  }
}

export function persistLanguageSettings(settings: SystemLanguageSettings) {
  if (typeof window === "undefined") return

  try {
    window.localStorage.setItem(
      LANGUAGE_SETTINGS_STORAGE_KEY,
      JSON.stringify(settings)
    )
  } catch {
    // Ignore write failures (e.g. disabled storage).
  }
}
