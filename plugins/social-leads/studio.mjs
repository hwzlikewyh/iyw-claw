// 仅用于本机审阅已制好的插件，页面和读写均来自候选包，不进入分发内容。
import { createServer } from "node:http"
import { randomUUID } from "node:crypto"
import { mkdir, readFile, writeFile } from "node:fs/promises"
import { join, resolve } from "node:path"
import { parseArgs } from "node:util"
import { PluginRpc } from "../../src-tauri/experts/skills/plugin-creator/scripts/native-plugin/rpc.mjs"

const { values } = parseArgs({ options: {
  package: { type: "string" }, profile: { type: "string" }, import: { type: "string" }, label: { type: "string" },
  catalog: { type: "string" },
} })
if (!values.package || !values.profile) throw Error("请提供 --package 插件包目录和 --profile 独立预览目录")
const root = resolve(values.package)
const profile = resolve(values.profile)
const json = async (file) => JSON.parse((await readFile(file, "utf8")).replace(/^\uFEFF/, ""))
const manifest = await json(join(root, ".iyw-plugin.json"))
const app = manifest.components.apps[0]
const runtime = manifest.components.runtimes[0]
const HOST = "127.0.0.1"
const TIMEOUT = 30_000
const MAX_BYTES = 7 * 1024 * 1024
const IDLE = 12 * 60 * 60 * 1000
const prefix = "/" + randomUUID() + "/"
const RUNTIME_PATH = "runtime/leads.mjs"
const resources = new Map()
if (manifest.name !== "iyw-social-leads" || !/^\d+\.\d+\.\d+$/u.test(manifest.version) ||
  app.resourceUri !== "ui://social-leads/inbox.html" || runtime.entrypoint !== RUNTIME_PATH) {
  throw Error("请使用本仓库制包脚本生成的社媒线索候选目录")
}
await mkdir(profile, { recursive: true, mode: 0o700 })
const client = new PluginRpc({ entrypoint: join(root, RUNTIME_PATH), cwd: root, timeout: TIMEOUT,
  env: { IYW_WORKSPACE_DIR: profile, IYW_PLUGIN_DATA_DIR: join(profile, "preview-data") } })
const files = ["dy_videos", "dy_comments", "annotations", "oneshot", "replies", "hooks", "scripts"]

async function originalFile(folder, key) {
  const name = key + ".json"
  try { return [name, await json(join(folder, name))] }
  catch (error) {
    if (error.code === "ENOENT" && !["dy_videos", "dy_comments"].includes(key)) return null
    throw error
  }
}

async function readOriginals() {
  if (!values.import) return { covers: [] }
  const folder = resolve(values.import)
  const videos = await json(join(folder, "dy_videos.json"))
  const covers = []
  for (const video of videos) {
    if (!/^\d{1,32}$/u.test(video.itemId)) continue
    const name = video.itemId + ".jpg"
    const bytes = await readFile(join(folder, "../assets/covers", name)).catch(() => null)
    if (!bytes?.length) continue
    resources.set("covers/" + name, ["image/jpeg", bytes])
    covers.push(String(video.itemId))
  }
  const state = await client.call("tools/call", { name: "read_lead_inbox", arguments: {} })
  if (state.structuredContent?.revision !== 0) return { covers }
  const entries = await Promise.all(files.map((key) => originalFile(folder, key)))
  return { covers, data: Object.fromEntries(entries.filter(Boolean)), label: values.label?.trim().slice(0, 100) }
}

// 预览仅读取显式提供的公开模型目录字段，不读取登录信息，也不从磁盘推测账号路由组。
async function cachedChoices() {
  if (!values.catalog) return []
  const { models } = await json(resolve(values.catalog))
  if (!Array.isArray(models)) throw Error("本机模型目录格式无效")
  const maxId = 256, maxLabel = 100
  const usable = (item) => item?.capabilities?.structured_output === true && typeof item.id === "string" &&
    item.id.length > 0 && item.id.length <= maxId && !/^route-group:/iu.test(item.id) && !/[\p{Cc}\p{Cf}]/u.test(item.id)
  return models.filter(usable).map(({ id, display_name }) => ({
    value:id, name:String(display_name || id).slice(0, maxLabel), kind:"model",
  }))
}

async function prepare() {
  await client.initialize()
  const { contents } = await client.call("resources/read", { uri: app.resourceUri })
  const init = await readOriginals()
  init.choices = await cachedChoices()
  const host = await readFile(new URL("./studio-host.js", import.meta.url), "utf8")
  const icon = await readFile(new URL("./social-leads.svg", import.meta.url))
  resources.set("social-leads.svg", ["image/svg+xml", icon])
  const page = `<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
    <meta name="viewport" content="width=device-width,initial-scale=1"><title>社媒线索 · 本机预览 ${manifest.version}</title>
    <link rel="icon" type="image/svg+xml" href="social-leads.svg">
    <style>html,body,iframe{margin:0;border:0;width:100%;height:100%;display:block;overflow:hidden}</style>
    </head><body><iframe title="社媒线索" allow="clipboard-write"></iframe><script src="host.js"></script></body></html>`
  resources.set("", ["text/html; charset=utf-8", page])
  resources.set("host.js", ["text/javascript; charset=utf-8", host])
  resources.set("init", ["application/json", JSON.stringify(init)])
  resources.set("app", ["text/html; charset=utf-8", contents[0].text])
}

async function invoke(request) {
  let size = 0
  const chunks = []
  for await (const part of request) {
    size += part.length
    if (size > MAX_BYTES) throw Error("预览请求过大")
    chunks.push(part)
  }
  const { name, arguments: args } = JSON.parse(Buffer.concat(chunks).toString("utf8"))
  if (!["read_lead_inbox", "save_lead_inbox"].includes(name)) throw Error("预览仅允许本地读写")
  const result = await client.call("tools/call", { name, arguments: args })
  if (!result.isError && name === "save_lead_inbox") {
    const { covers, choices } = JSON.parse(resources.get("init")[1])
    resources.set("init", ["application/json", JSON.stringify({ covers, choices })])
  }
  return ["application/json", JSON.stringify(result)]
}

function getResource(request, host) {
  if (request.headers.host !== host || !request.url.startsWith(prefix)) return
  if (request.headers.origin && request.headers.origin !== "http://" + host) return
  const key = request.url.slice(prefix.length)
  if (request.method === "GET") return resources.get(key)
  if (request.method !== "POST" || key !== "rpc" || !request.headers.origin) return
  if (request.headers["content-type"] === "application/json") return invoke(request)
}

const security = {
  "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff", "Referrer-Policy": "no-referrer",
  "Cross-Origin-Resource-Policy": "same-origin", "X-Frame-Options": "SAMEORIGIN",
  "Content-Security-Policy": "default-src 'none'; script-src 'self' 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self'; connect-src 'self'; frame-src 'self'; frame-ancestors 'self'; base-uri 'none'; form-action 'none'",
}
let idle
const server = createServer(async (request, response) => {
  try {
    const resource = await getResource(request, HOST + ":" + server.address().port)
    if (!resource) return response.writeHead(404).end()
    idle?.refresh()
    response.writeHead(200, { ...security, "Content-Type": resource[0] }).end(resource[1])
  } catch {
    response.writeHead(400, security).end()
  }
})

async function close() {
  clearTimeout(idle)
  server.close()
  await client.close()
}

try {
  await prepare()
  await new Promise((done, fail) => server.once("error", fail).listen(0, HOST, done))
  const url = "http://" + HOST + ":" + server.address().port + prefix
  await writeFile(join(profile, "studio.url"), "[InternetShortcut]\r\nURL=" + url + "\r\n", { mode: 0o600 })
  idle = setTimeout(close, IDLE)
  process.once("SIGINT", close)
  process.once("SIGTERM", close)
  console.log("社媒线索已就绪，打开预览目录内的 studio.url 即可。")
} catch (error) {
  await close()
  console.error("社媒线索本机预览启动失败，请检查候选目录、导入文件和预览目录。", error.code ?? error.name)
  process.exitCode = 1
}
