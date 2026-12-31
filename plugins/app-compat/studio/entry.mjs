#!/usr/bin/env node
import { existsSync, mkdirSync } from "node:fs"
import { join, isAbsolute } from "node:path"
import { pathToFileURL } from "node:url"
import { conversationFilm, useFusionSession } from "../src/fusion-session.mjs"
import { studioRoot } from "./engine.mjs"

useFusionSession()
const env = process.env
const home = env.OPENFILM_HOME,
  shared = env.OPENFILM_SHARED_HOME
if (!home || !isAbsolute(home) || !shared || !isAbsolute(shared))
  throw Error("请从原助理项目或会话内打开剪辑台")
if (!existsSync(shared)) mkdirSync(shared, { recursive: true, mode: 0o700 })
const root = studioRoot(shared)
env.OPENFILM_PLUGINS = join(root, "plugins")
env.OPENFILM_NO_UPDATE_CHECK = "1"
env.OPENFILM_NO_BROWSER = "1"
env.OPENFILM_NO_STATS = "1"
env.OPENFILM_STUDIO_PORT = "0"
// 旧进程仍持有 .film 时先复用它。新版的 projectAround 在查找目录阶段就会迁移历史。
async function useEarlierStudio() {
  if (!existsSync(join(home, "run.json"))) return false
  const client = await import(pathToFileURL(join(root, "studio/client.mjs")))
  const active = await client.running()
  if (!active || !client.olderThanThis(active.version, "0.5.0")) return false
  const notice = "旧版剪辑台仍在运行，保存并退出后再打开即可使用新版本。"
  if (process.argv[2] !== "open" || process.argv.length > 3) throw Error(notice)
  const { url, project } = await client.openInStudio(null, {
    fallback: 0,
    now: false,
  })
  if (project) console.log("project  " + project.path)
  console.log("Studio   " + (env.IYW_STUDIO_SKILL ? "已在原助理内打开" : url))
  console.error(notice)
  return true
}

async function launch() {
  if (await useEarlierStudio()) return
  if (process.argv[2] === "open" && process.argv.length === 3) {
    const selected = conversationFilm(process.cwd())
    if (selected) process.argv.push(selected)
  }
  await import(pathToFileURL(join(root, "bin/openfilm.mjs")))
}

await launch()
