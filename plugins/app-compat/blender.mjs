import { execFileSync } from "node:child_process"
import {
  cp,
  mkdir,
  mkdtemp,
  readFile,
  realpath,
  rm,
  writeFile,
} from "node:fs/promises"
import path from "node:path"
import { fileURLToPath } from "node:url"

const version = "0.5.2"
const name = "iyw-blender"
const scripts = fileURLToPath(
  new URL(
    "../../src-tauri/experts/skills/plugin-creator/scripts/",
    import.meta.url
  )
)
const readJson = async (file) => JSON.parse(await readFile(file, "utf8"))
const save = (file, value) =>
  writeFile(file, JSON.stringify(value, null, 2) + "\n")
const run = (tool, args, env = {}) =>
  execFileSync(process.execPath, [path.join(scripts, tool), ...args], {
    stdio: "inherit",
    windowsHide: true,
    env: { ...process.env, ...env },
  })

async function adaptServer(root) {
  const file = path.join(root, "dist/server.mjs")
  let text = await readFile(file, "utf8")
  for (const [from, to] of [
    [
      '"--factory-startup",',
      '"--factory-startup",\n        "--disable-autoexec",',
    ],
    [
      "process.env.ZCODE_WORKSPACE_ROOT || process.cwd()",
      "process.env.IYW_WORKSPACE_DIR || process.cwd()",
    ],
    [
      "process.env.ZCODE_PLUGIN_DATA?.trim()",
      "process.env.IYW_PLUGIN_DATA_DIR?.trim()",
    ],
    ["process.env.ZCODE_BLENDER_PATH || void 0", "void 0"],
    [
      'options.configuredPath ?? env.ZCODE_BLENDER_PATH ?? ""',
      'options.configuredPath ?? ""',
    ],
    [
      "pathEnv.split(delimiter).filter(Boolean)",
      "pathEnv.split(delimiter).filter(isAbsolute)",
    ],
    [
      'description: "Lightweight Three.js finished-model',
      'title: "Blender 3D 预览",\n        description: "Lightweight Three.js finished-model',
    ],
  ]) {
    if (text.split(from).length !== 2)
      throw Error("Blender viewer source changed")
    text = text.replace(from, to)
  }
  await writeFile(
    file,
    text.replaceAll(
      "ZCode's interactive Blender viewer panel",
      "the 原助理 Blender viewer"
    )
  )
}

async function prepare(source, root) {
  const upstream = await readJson(
    path.join(source, ".zcode-plugin/plugin.json")
  )
  if (
    upstream.name !== "blender" ||
    upstream.version !== version ||
    upstream.license !== "GPL-3.0-or-later"
  )
    throw Error("Blender plugin source does not match")
  for (const item of ["LICENSE", "dist", "skills"]) {
    await cp(path.join(source, item), path.join(root, item), {
      recursive: true,
    })
  }
  await adaptServer(root)
  const skill = path.join(root, "skills/cli/SKILL.md")
  const guide = (await readFile(skill, "utf8")).replaceAll("ZCode", "原助理")
  await writeFile(
    skill,
    guide +
      "\n\n## 原助理工作台\n\n在当前项目通过侧栏打开 Blender 3D 预览。先按 search_iyw_capabilities 发现工具，再按实际 capability_id 调用 invoke_iyw_capability。预览只读取工作区内的模型，优先使用 GLB。打开 .blend 需要已安装 Blender，转出缓存时禁用自动执行，不修改源文件。没有明确授权不要安装应用或打开外部窗口。\n"
  )
  await describe(root, upstream)
}

async function describe(root, upstream) {
  await mkdir(path.join(root, ".codex-plugin"))
  await save(path.join(root, ".codex-plugin/plugin.json"), {
    name,
    version,
    description: "在项目中使用 Blender 建模并预览成品",
    license: upstream.license,
    skills: "skills",
    mcpServers: ".mcp.json",
  })
  await writeFile(
    path.join(root, "entry.mjs"),
    `import { main } from "./dist/server.mjs"
if(!process.env.IYW_WORKSPACE_DIR || !process.env.IYW_PLUGIN_DATA_DIR) throw Error("Missing 原助理 project context")
await main()
`
  )
  await save(path.join(root, ".mcp.json"), {
    mcpServers: {
      blender: { command: "node", args: ["entry.mjs"], cwd: ".", env: {} },
    },
  })
  await save(path.join(root, "PROVENANCE.json"), {
    upstream: "official-plugin-catalog",
    slug: "blender",
    nativeVersion: version,
    author: upstream.author,
    license: upstream.license,
    changes: [
      "managed-workspace",
      "managed-cache",
      "no-blend-autoexec",
      "workbench-project",
    ],
  })
}

async function finish(output) {
  const file = path.join(output, ".iyw-plugin.json")
  const manifest = await readJson(file)
  const page = manifest.components.apps.find(
    (a) => a.key === "app-blender-show-model"
  )
  if (page?.resourceUri !== "ui://blender/panel.html")
    throw Error("Blender page not found")
  page.key = "workbench-project-blender"
  manifest.permissions.workspace.read = ["**"]
  manifest.permissions.host = []
  await save(file, manifest)
  run("validate_plugin_preparation.mjs", [output])
}

const [, , src, dest, minimum] = process.argv
if (!src || !dest)
  throw Error(
    "Use blender.mjs <upstream> <new-output-parent> [released-minimum]"
  )
const source = await realpath(src)
const parent = path.resolve(dest)
if (parent === source || parent.startsWith(source + path.sep))
  throw Error("Output must stay outside upstream")
await mkdir(parent, { recursive: true })
const stage = await mkdtemp(path.join(parent, ".blender-port-"))
try {
  const author = path.join(stage, "author")
  const workspace = path.join(stage, "workspace")
  const dataDir = path.join(stage, "profile")
  for (const dir of [author, workspace, dataDir]) await mkdir(dir)
  await prepare(source, author)
  const args = ["--source", author, "--output", parent]
  if (minimum) args.push("--min-client-version", minimum)
  run("import-native-plugin.mjs", args, {
    IYW_WORKSPACE_DIR: workspace,
    IYW_PLUGIN_DATA_DIR: dataDir,
    HOME: dataDir,
    USERPROFILE: dataDir,
  })
  await finish(path.join(parent, name))
} finally {
  if (
    path.dirname(stage) === parent &&
    path.basename(stage).startsWith(".blender-port-")
  )
    await rm(stage, { recursive: true, force: true })
}
