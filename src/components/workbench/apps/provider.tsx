"use client"

import {
  createContext,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import { useBrandVisibility } from "@/lib/brand-visibility"
import { buildEntries, type Placement } from "./entries"
import { usePreferences, useWorkbenchScope } from "./preferences"
import { useAppCatalog } from "./use-app-catalog"
import { watchBindings } from "./session"
import { useNavigation } from "./navigation"
import { useLaunchHome } from "./home"
import { EntrySettings } from "./settings"
import { ProjectPicker } from "./project-picker"

function useApps() {
  const scope = useWorkbenchScope()
  const preferences = usePreferences(scope)
  const catalog = useAppCatalog(scope)
  const folders = useAppWorkspaceStore((s) => s.allFolders)
  const [slot, setSlot] = useState<HTMLDivElement | null>(null)
  const visible = useBrandVisibility()
  const projects = useMemo(() => {
    const ids = new Set(
      folders.filter((f) => f.kind !== "chat").map((f) => f.id)
    )
    return preferences.projects.filter((p) => ids.has(p.folderId))
  }, [folders, preferences.projects])
  const entries = buildEntries(catalog.apps, projects)
  const nav = useNavigation(scope, entries)
  const pinned = (placement: Placement) =>
    preferences.pins.flatMap((pin) => {
      const item = entries.get(pin.id)
      if (!item || pin.placement !== placement) return []
      return item.mode === "project" &&
        !item.project &&
        !visible("projects.add")
        ? []
        : [item]
    })
  useEffect(() => watchBindings(scope), [scope])
  useLaunchHome(
    !!scope && !catalog.loading,
    entries.get(preferences.home ?? ""),
    (entry) => void nav.openEntry(entry, true)
  )
  return { ...nav, scope, preferences, entries, catalog, pinned, slot, setSlot }
}

const Context = createContext<ReturnType<typeof useApps> | null>(null)
export function useOptionalApps() {
  return useContext(Context)
}
export function useWorkbenchApps() {
  const value = useOptionalApps()
  if (!value) throw Error("WorkbenchAppsProvider missing")
  return value
}

export function WorkbenchAppsProvider({ children }: { children: ReactNode }) {
  const value = useApps()
  const visible = useBrandVisibility()
  return (
    <Context.Provider value={value}>
      {children}
      {value.dialog?.kind === "settings" && value.catalog.allowed && (
        <EntrySettings key={value.scope} />
      )}
      {value.dialog?.kind === "project" && visible("projects.add") && (
        <ProjectPicker key={value.scope} defaultId={value.dialog.id} />
      )}
    </Context.Provider>
  )
}
