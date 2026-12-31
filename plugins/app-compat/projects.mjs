import {
  cp,
  lstat,
  mkdir,
  mkdtemp,
  readFile,
  realpath,
  rename,
  rm,
  writeFile,
} from "node:fs/promises"
import path from "node:path"
import { execFileSync } from "node:child_process"
import { fileURLToPath } from "node:url"
import { minimumClientVersion } from "../../src-tauri/experts/skills/plugin-creator/scripts/native-plugin/client-version.mjs"
import { replaceOnce } from "./patches.mjs"
import { boardStart } from "./diagram-start.mjs"
import { adaptCowart } from "./cowart-project.mjs"

const titles = {
  gridcraft: "GridCraft 表格",
  wordcraft: "WordCraft 文档",
  deckcraft: "DeckCraft 演示",
  cadcraft: "CADCraft 制图",
  designcraft: "DesignCraft 设计",
  soundcraft: "SoundCraft 音频",
  vectorcraft: "VectorCraft 矢量图",
  "image-editor": "图像编辑",
  pdfcraft: "PDF 编辑",
  excalidraw: "Excalidraw 白板",
  cowart: "Cowart 画布",
}
const read = async (f) => JSON.parse(await readFile(f, "utf8"))
const write = (f, data) => writeFile(f, JSON.stringify(data, null, 2) + "\n")
const validator = fileURLToPath(
  new URL(
    "../../src-tauri/experts/skills/plugin-creator/scripts/validate_plugin_preparation.mjs",
    import.meta.url
  )
)

function target(name) {
  const key = name.replace(/^iyw-/u, "")
  const title = titles[key]
  if (!Object.hasOwn(titles, key)) throw Error("Unknown published plugin")
  if (name === "cowart")
    return { title, old: "0.1.29", version: "0.1.31", canvas: true }
  if (key === "excalidraw")
    return { title, old: "0.3.7", version: "0.3.9", diagram: true }
  if (key === "image-editor" || key === "pdfcraft")
    return { title, old: "0.1.0", version: "0.1.1", storage: true }
  return { title, old: "0.2.6", version: "0.2.7" }
}

function scopedBridge(server) {
  const replacements = [
    [
      "var metadata = {",
      "var conversationScope = installConversationScope(server);\nvar metadata = {",
    ],
    [
      "const bridge = new EditorBridge();",
      'const bridge = conversationScope.proxy("bridge", () => new EditorBridge());',
    ],
    [
      "const outputs = /* @__PURE__ */ new Map();",
      'const outputs = conversationScope.proxy("outputs", () => new Map());',
    ],
  ]
  for (const [before, after] of replacements)
    server = replaceOnce(server, before, after)
  return (
    'import { installConversationScope } from "./iyw-conversations.mjs";\n' +
    server
  )
}

async function adaptStorage(root, native, config) {
  const { title, version } = config
  const dist = path.join(root, "source/dist")
  const assets = await read(path.join(dist, "assets.json"))
  if (assets.version !== config.old)
    throw Error("Unexpected managed editor version")
  await write(path.join(dist, "assets.json"), { ...assets, title, version })
  const provenance = path.join(root, "source/port-provenance.json")
  const record = await read(provenance)
  record.changes.push("trusted-draft-handoff")
  await write(provenance, { ...record, version })
  native.source.version = version
  const report = path.join(root, "port-inspection.json")
  const previous = await read(report)
  previous.server.version = version
  previous.resources.find((item) => item.name === "panel").title = title
  await write(report, previous)
  await cp(
    new URL("../craft-ports/storage.mjs", import.meta.url),
    path.join(dist, "iyw-storage.mjs")
  )
}

async function updateEditor(root, native, config) {
  const dist = path.join(root, "source/dist")
  const panel = path.join(dist, "panel.html"),
    file = path.join(dist, "server.mjs")
  const header = 'server.registerResource("panel", panelUri, {'
  const oldTitle = Object.values(native.connectors)[0].resources.find(
    (entry) => entry.name === "panel"
  )?.title
  const previous = oldTitle ? header + '\n  title: "' + oldTitle + '",' : header
  let server = replaceOnce(
    await readFile(file, "utf8"),
    previous,
    header + '\n  title: "' + config.title + '",'
  )
  let html = await readFile(panel, "utf8")
  if (config.storage) {
    await adaptStorage(root, native, config)
    html = replaceOnce(
      html,
      'version:"' + config.old + '"',
      'version:"' + config.version + '"'
    )
  } else server = scopedBridge(server)
  await cp(
    new URL("../craft-ports/conversations.mjs", import.meta.url),
    path.join(dist, "iyw-conversations.mjs")
  )
  await writeFile(file, server)
  await writeFile(panel, renamePage(html, config.title))
}

function renamePage(html, title) {
  const old = html.match(/<title>[^<]+<\/title>/u)?.[0]
  if (!old) throw Error("Missing widget title")
  return replaceOnce(html, old, "<title>" + title + "</title>")
}

async function updateDiagram(root, title) {
  const server = path.join(root, "source/dist/server.mjs")
  const panel = path.join(root, "source/dist/ui/panel.html")
  const header = 'PANEL_URI,\n    { mimeType: "text/html;profile=mcp-app" },'
  await writeFile(
    server,
    replaceOnce(
      await readFile(server, "utf8"),
      header,
      header.replace("mimeType:", 'title: "' + title + '", mimeType:')
    )
  )
  await boardStart(path.dirname(panel))
  await writeFile(panel, renamePage(await readFile(panel, "utf8"), title))
}

function launchPage({ name, components }, config) {
  const slug = name.replace(/^iyw-/u, "")
  const connector = config.storage ? "editor" : slug
  let pageKey = "app-" + connector + "-open-editor"
  if (config.canvas) pageKey = "cowart-canvas"
  if (config.diagram) pageKey = "app-excalidraw-open-diagram"
  const matches = components.apps.filter((a) => a.key === pageKey)
  const page = matches[0]
  if (
    matches.length !== 1 ||
    !page.displayModes.includes("fullscreen") ||
    !page.resourceUri.startsWith("ui://")
  )
    throw Error("Invalid project page")
  const tool = components.capabilities.find(
    (c) => c.key === page.capabilityKey
  )?.toolName
  const expected = config.canvas
    ? "render_cowart_canvas_widget"
    : config.diagram
      ? "open_diagram"
      : "open_editor"
  if (tool !== expected) throw Error("Unexpected project capability")
  return page
}

async function adapt(root, manifest, config) {
  const page = launchPage(manifest, config)
  if (config.canvas) return adaptCowart(root)
  const file = path.join(root, "native-plugin.json")
  const native = await read(file)
  const resource = native.connectors[page.connectorKey].resources.find(
    (item) => item.uri === page.resourceUri
  )
  if (!resource) throw Error("Missing main resource")
  if (config.diagram) await updateDiagram(root, config.title)
  else await updateEditor(root, native, config)
  resource.title = config.title
  await write(file, native)
}

async function stagePackage(root, manifest, { config, minimum }) {
  await adapt(root, manifest, config)
  manifest.version = config.version
  if (!minimum) delete manifest.minClientVersion
  if (minimum) manifest.minClientVersion = minimum
  await write(path.join(root, ".iyw-plugin.json"), manifest)
  const info = config.canvas
    ? "侧栏进入当前项目画布，启动时不依赖聊天工具输出。关闭页面和服务端的自动使用统计。"
    : config.diagram
      ? "宿主未提供会话状态时跳过最近标签同步，保留项目文件保存和失败提示。\n\n# 0.3.8\n\n侧栏可新建画板、导入文件或打开项目内已有画板。"
      : "侧栏可启动编辑器，按宿主会话隔离编辑连接，草稿可接续首次正式会话。"
  const file = path.join(root, "IYW_COMPAT_CHANGES.md")
  const prior = await readFile(file, "utf8").catch((e) => {
    if (e.code !== "ENOENT") throw e
    return ""
  })
  await writeFile(
    file,
    "# " +
      config.version +
      "\n\n" +
      info +
      "保留旧入口、权限、许可及上游版本记录。\n\n" +
      prior
  )
  execFileSync(process.execPath, [validator, root], {
    stdio: "inherit",
    windowsHide: true,
  })
}

async function build(input, parent, minimum) {
  const source = await realpath(input)
  const manifest = await read(path.join(source, ".iyw-plugin.json"))
  const config = target(manifest.name)
  if (
    manifest.version !== config.old ||
    manifest.name !== path.basename(source)
  )
    throw Error("Unexpected published source")
  for (const name of [
    ".codex-plugin/plugin.json",
    ".claude-plugin/plugin.json",
    ".mcp.json",
  ]) {
    const present = await lstat(path.join(source, name)).catch((error) => {
      if (error.code !== "ENOENT") throw error
    })
    if (present) throw Error("Use a clean v2 archive without " + name)
  }
  const dest = path.join(parent, manifest.name)
  await lstat(dest).then(
    () => {
      throw Error("Use a new output directory")
    },
    (e) => {
      if (e.code !== "ENOENT") throw e
    }
  )
  const stage = await mkdtemp(path.join(parent, ".project-port-"))
  try {
    const root = path.join(stage, manifest.name)
    await cp(source, root, {
      recursive: true,
      errorOnExist: true,
      force: false,
    })
    await stagePackage(root, manifest, { config, minimum })
    await rename(root, dest)
    console.log(manifest.name, manifest.version, config.title)
  } finally {
    if (
      path.dirname(stage) === parent &&
      path.basename(stage).startsWith(".project-port-")
    )
      await rm(stage, { force: true, recursive: true })
  }
}

const [src, dest, version] = process.argv.slice(2)
const minimum = minimumClientVersion(version)
if (!src || !dest)
  throw Error(
    "Usage: projects.mjs <verified-packages> <new-output-parent> [released-minimum]"
  )
const source = await realpath(src)
await mkdir(dest, { recursive: true })
const parent = await realpath(dest)
const relative = path.relative(source, parent)
if (!relative.startsWith(".." + path.sep) && !path.isAbsolute(relative))
  throw Error("Output must stay outside source")
for (const key of Object.keys(titles))
  await build(
    path.join(source, key === "cowart" ? key : "iyw-" + key),
    parent,
    minimum
  )
