import {
  createFileTreeEntry,
  readFileForEdit,
  saveFileContent,
} from "@/lib/api"
import { brandVisible } from "@/lib/brand-visibility"
import { toErrorMessage } from "@/lib/app-error"
import { joinFsPath } from "@/lib/path-utils"
import { getTransport } from "@/lib/transport"
import { OPENFILM_STUDIO_APP_KEY, readPluginPanels } from "@/lib/plugin-panel"
import { useAppWorkspaceStore } from "@/stores/app-workspace-store"
import {
  matchingProject,
  projectEntry,
  sameApp,
  type AppEntry,
} from "./entries"
import { readPreferences, updatePreferences } from "./preferences"

const FILM = "film.html"
const EMPTY_FILM =
  '<!doctype html>\n<html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=1920, height=1080"><title>OpenFilm</title></head><body></body></html>\n'
export const MAX_LENGTH = 80
export const validProjectName = (name: string) =>
  !!name &&
  name.length <= MAX_LENGTH &&
  !/[<>:"/\\|?*\p{Cc}]|[. ]$/u.test(name) &&
  !/^(con|prn|aux|nul|com\d|lpt\d)(\.|$)/i.test(name)

type CreateInput = {
  entry: AppEntry
  name: string
  parent: string
  scope: string
  current: () => boolean
}

async function initializeFilm(path: string, check: () => void) {
  await createFileTreeEntry(path, "", FILM, "file")
  check()
  const original = await readFileForEdit(path, FILM)
  if (original.content || original.readonly)
    throw Error("项目文件不可写或已被修改")
  check()
  await saveFileContent(path, FILM, EMPTY_FILM, original.etag)
}

export function touchProject(scope: string, item: AppEntry) {
  const project = item.project
  if (!project) return
  updatePreferences(scope, (value) => {
    const others = value.projects.filter(
      (p) => p.folderId !== project.folderId || p.appId !== project.appId
    )
    value.projects = [{ ...project, visited: Date.now() }, ...others]
    value.lastCreator = project.appId
  })
}

function existingProject(scope: string, entry: AppEntry, name: string) {
  const folders = useAppWorkspaceStore.getState().allFolders
  const ids = new Set(folders.filter((f) => f.kind !== "chat").map((f) => f.id))
  const projects = readPreferences(scope).projects.filter((p) =>
    ids.has(p.folderId)
  )
  return matchingProject(projects, entry.id, name)
}

export async function createProject(input: CreateInput) {
  const { entry, scope, parent } = input
  const name = input.name.trim()
  if (!validProjectName(name))
    throw Error("请填写 1–80 个字符的有效项目名，不能包含路径分隔符或保留名")
  if (!parent || entry.mode !== "project" || entry.project)
    throw Error("请选择插件和项目所在目录")
  const backend = getTransport()
  const check = () => {
    if (
      !input.current() ||
      backend !== getTransport() ||
      !brandVisible("projects.add")
    )
      throw Error("账号、权限或工作区已变化")
  }
  check()
  const catalog = await readPluginPanels(null, backend)
  check()
  const authorized = catalog.some(
    (row) =>
      sameApp(entry.app, row) &&
      ["available", "context_required"].includes(row.state)
  )
  if (!authorized) throw Error("该插件不可用，请检查安装与组织授权")
  const found = existingProject(scope, entry, name)
  if (found) return projectEntry(entry, found)
  const relative = await createFileTreeEntry(parent, "", name, "dir")
  const path = joinFsPath(parent, relative)
  try {
    return await finishProject({ ...input, name }, path, check)
  } catch (cause) {
    if (!input.current()) throw cause
    throw Error(`已保留新建目录 ${path}。${toErrorMessage(cause)}`)
  }
}

async function finishProject(
  input: CreateInput,
  path: string,
  check: () => void
) {
  const { entry, scope, name } = input
  check()
  if (
    entry.app.pluginSlug === "iyw-openfilm" &&
    entry.app.appKey === OPENFILM_STUDIO_APP_KEY
  )
    await initializeFilm(path, check)
  check()
  const folder = await useAppWorkspaceStore.getState().openFolder(path)
  check()
  const item = projectEntry(entry, {
    appId: entry.id,
    name,
    folderId: folder.id,
    visited: Date.now(),
  })
  touchProject(scope, item)
  console.info("[workbench] project initialized", {
    app: entry.app.appKey,
    folder: folder.id,
  })
  return item
}
