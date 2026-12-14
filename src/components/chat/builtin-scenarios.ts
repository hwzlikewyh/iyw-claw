import {
  BarChart3,
  BriefcaseBusiness,
  ChartNoAxesCombined,
  ClipboardList,
  FileText,
  Network,
  Package,
  Sparkles,
} from "lucide-react"

import type { ScenarioPreferences } from "./scenario-preferences"

const actions = [
  ["create-skill", Sparkles, "composer.skills"],
  ["create-plugin", Package, "composer.plugins"],
  ["create-connector", Network, "composer.connectors"],
  ["review", ChartNoAxesCombined],
  ["training", BriefcaseBusiness],
  ["proposal", BarChart3],
  ["minutes", FileText],
  ["tracker", ClipboardList],
] as const

export function builtinScenarios(
  preferences: ScenarioPreferences,
  visible: (feature: string) => boolean
) {
  return actions
    .map(([key, icon, feature], index) => {
      const pref = preferences["iyw-local-actions-" + key]
      return {
        key,
        icon,
        hidden: pref?.hidden || (feature && !visible(feature)),
        prompt: pref?.promptOverride,
        order: pref?.sortOrder ?? index,
      }
    })
    .filter((action) => !action.hidden)
    .sort((a, b) => a.order - b.order)
}
