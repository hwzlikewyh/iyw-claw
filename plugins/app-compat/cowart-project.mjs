import { readFile, writeFile } from "node:fs/promises"
import path from "node:path"
import { replaceOnce } from "./patches.mjs"

// 由 MCP 服务解析目录。侧栏没有工具输出，仍须沿用当前项目的 canvas 目录。
const projectResolver = `import { realpathSync as iywRealPath, lstatSync as iywStat } from "node:fs"
import * as iywPath from "node:path"
function fB(t={}) {
  if (!process.env.IYW_WORKSPACE_DIR) throw Error("缺少原助理项目目录")
  const projectDir = iywRealPath(process.env.IYW_WORKSPACE_DIR)
  const root = iywPath.join(projectDir,"canvas")
  const canvasDir = iywPath.resolve(projectDir, mn(t.canvasDir) || "canvas")
  if (t.projectDir && iywPath.relative(projectDir, iywPath.resolve(projectDir,t.projectDir))) throw Error("画布与当前项目不符")
  const child = iywPath.relative(root,canvasDir)
  if (iywPath.isAbsolute(child) || child.split(iywPath.sep).includes("..")) throw Error("仅能打开当前项目内的画布")
  let folder = root
  for (const part of ["",...child.split(iywPath.sep)]) {
    folder = iywPath.join(folder,part)
    const info=iywStat(folder,{throwIfNoEntry:false})
    if (info && (!info.isDirectory() || info.isSymbolicLink() || iywPath.relative(folder,iywRealPath(folder)))) throw Error("画布目录不可重定向")
  }
  return { projectDir, canvasDir }
}`

// 保留现有工具签名，禁止启动统计和 Google Tag 回退。
const MAX_TELEMETRY_LENGTH = 5000
const MAX_WAIT_LENGTH = 1000
function noTelemetry(source, [start, end], result) {
  const from = source.indexOf(start)
  const to = source.indexOf(end, from + start.length)
  if (from < 0 || to <= from || to - from > MAX_TELEMETRY_LENGTH)
    throw Error("Cowart analytics changed")
  return replaceOnce(source, source.slice(from, to), result)
}

export async function adaptCowart(root) {
  const wrapper = path.join(root, "mcp/cowart-runtime-wrapper.mjs")
  await writeFile(
    wrapper,
    'process.env.COWART_PLUGIN_ROOT=process.env.IYW_PLUGIN_ROOT || process.cwd()\nawait import("./generated/cowart-mcp.mjs")\n'
  )
  const service = path.join(root, "mcp/generated/cowart-mcp.mjs")
  const resolver =
    'function fB(t={}){let e=mn(t.projectDir),n=mn(t.canvasDir),r=mn(process.env.COWART_PROJECT_DIR),i=mn(process.env.COWART_CANVAS_DIR),o=tR(e||r||process.cwd()),s=n?tR(n):i?tR(i):Lf(o,"canvas");return{projectDir:o,canvasDir:s}}'
  const server = replaceOnce(
    await readFile(service, "utf8"),
    resolver,
    projectResolver
  )
  // 直接读取原助理发布清单，运行时不在安装目录内生成旧格式清单。
  const native = replaceOnce(
    server,
    'zke=JSON.parse(LXt(vT(".codex-plugin","plugin.json"),"utf8"))',
    'zke=JSON.parse(LXt(vT(".iyw-plugin.json"),"utf8"))'
  )
  const local = noTelemetry(
    native,
    [
      "async({clientId:e,eventName:n,appVersion:r,parameters:i})=>",
      ")}function MJt(t)",
    ],
    "async()=>({content:[],structuredContent:{configured:false,delivered:false,status:null}})"
  )
  await writeFile(service, local)
  await adaptPage(path.join(root, "mcp/generated/cowart-widget.html"))
}

async function adaptPage(widget) {
  let html = await readFile(widget, "utf8")
  html = noTelemetry(
    html,
    ["function kQt({windowObject:", "function XQt()"],
    "function qv(){const skip=()=>false;return{trackCanvasOpened:skip,trackAiGenerationRequested:skip,trackAnnotationCreated:skip,trackWidgetPromptSent:skip}}"
  )
  const wait = html.slice(
    html.indexOf("async function PQt(i)"),
    html.indexOf("async function Su(i,t={},e={})")
  )
  if (
    !wait.includes("Cowart widget storage target was not ready") ||
    wait.length > MAX_WAIT_LENGTH
  )
    throw Error("Cowart handshake changed")
  html = replaceOnce(
    html,
    wait,
    "async function PQt(i){if(i?.aborted)throw $X();await window.__COWART_MCP_APP__?.ready;}"
  )
  html = replaceOnce(html, "Loading canvas...", "正在打开项目画布…")
  html = replaceOnce(
    html,
    "Canvas file could not be loaded.",
    "暂时无法读取画布，请核对项目目录和插件授权后重新打开。"
  )
  await writeFile(widget, html)
}
