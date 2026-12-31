import {
  OPENFILM_STUDIO_APP_KEY,
  workbenchMode,
  type PluginPanelChoice,
} from "@/lib/plugin-panel"
import { legacyPageMode } from "./legacy-pages"

export type Placement = "rail" | "workspace" | "none"
export type WorkbenchProject = {
  appId: string
  folderId: number
  name: string
  visited: number
}
export type AppEntry = {
  id: string
  label: string
  app: PluginPanelChoice
  mode: "single" | "project" | "page"
  project?: WorkbenchProject
}

// 沿用既有 app key，固定项和项目绑定不依赖名称或版本。
function entryMode(app: PluginPanelChoice) {
  if (
    app.appKey === OPENFILM_STUDIO_APP_KEY &&
    app.pluginSlug === "iyw-openfilm"
  )
    return "project"
  return workbenchMode(app.appKey) ?? legacyPageMode(app)
}

export function appEntry(app: PluginPanelChoice): AppEntry | null {
  if (!["context_required", "available"].includes(app.state)) return null
  const mode = entryMode(app)
  if (!mode) return null
  return {
    id: `app:${app.pluginId}:${app.appKey}`,
    label: app.label,
    app,
    mode,
  }
}

export function projectEntry(
  app: AppEntry,
  project: WorkbenchProject
): AppEntry {
  return {
    ...app,
    project,
    id: `${app.id}:folder:${project.folderId}`,
    label: project.name,
  }
}

export function buildEntries(apps: AppEntry[], projects: WorkbenchProject[]) {
  const entries = new Map(apps.map((app) => [app.id, app]))
  for (const project of projects) {
    const app = entries.get(project.appId)
    if (app?.mode !== "project" || app.project) continue
    const item = projectEntry(app, project)
    entries.set(item.id, item)
  }
  return entries
}

export function matchingProject(
  projects: WorkbenchProject[],
  appId: string,
  name: string
) {
  const normalized = name.trim().normalize("NFC").toLowerCase()
  return projects.find(
    (item) =>
      item.appId === appId &&
      item.name.trim().normalize("NFC").toLowerCase() === normalized
  )
}

export function sameApp(app: PluginPanelChoice, choice: PluginPanelChoice) {
  return (
    app.pluginId === choice.pluginId &&
    app.pluginSlug === choice.pluginSlug &&
    app.appKey === choice.appKey &&
    app.version === choice.version
  )
}
