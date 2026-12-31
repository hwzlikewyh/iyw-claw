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
import { usePanelSource } from "./open-projects"
import { ProjectInputs } from "./project-chat"
import { ProjectChooser } from "./project-switcher"
import { ExitProject } from "./exit-project"
import { ProjectNotes } from "./project-notes"

function useApps() {
  const scope = useWorkbenchScope()
  const preferences = usePreferences(scope)
  const catalog = useAppCatalog(scope)
  const folders = useAppWorkspaceStore((s) => s.allFolders)
  const [slot, setSlot] = useState<HTMLDivElement | null>(null)
  const [tools, setTools] = useState<HTMLDivElement | null>(null)
  const visible = useBrandVisibility()
  const projects = useMemo(() => {
    const ids = new Set(
      folders.filter((f) => f.kind !== "chat").map((f) => f.id)
    )
    return preferences.projects.filter((p) => ids.has(p.folderId))
  }, [folders, preferences.projects])
  const entries = buildEntries(catalog.apps, projects)
  const nav = useNavigation(scope, entries)
  const panels = usePanelSource(scope)
  const { inputs } = panels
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
  return {
    ...nav,
    scope,
    preferences,
    entries,
    catalog,
    pinned,
    slot,
    setSlot,
    tools,
    setTools,
    panels,
    inputs,
  }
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
  const { dialog, entries } = value
  const item =
    dialog && "id" in dialog && dialog.id ? entries.get(dialog.id) : undefined
  const parent = item?.project && entries.get(item.project.appId)
  return (
    <Context.Provider value={value}>
      <ProjectInputs.Provider value={value.inputs}>
        {children}
        {dialog?.kind === "choose" && item && <ProjectChooser app={item} />}
        {dialog?.kind === "exit" && item && parent && (
          <ExitProject key={value.scope + item.id} entry={item} app={parent} />
        )}
        {dialog?.kind === "notes" && item && parent && (
          <ProjectNotes key={value.scope + item.id} entry={item} />
        )}
        {value.dialog?.kind === "settings" && value.catalog.allowed && (
          <EntrySettings key={value.scope} />
        )}
        {value.dialog?.kind === "project" && visible("projects.add") && (
          <ProjectPicker key={value.scope} defaultId={value.dialog.id} />
        )}
      </ProjectInputs.Provider>
    </Context.Provider>
  )
}
