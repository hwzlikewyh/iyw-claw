import { cp, lstat, readFile, writeFile } from "node:fs/promises"
import path from "node:path"
import { repairCowart } from "./cowart.mjs"
import { repairCowartWorkspace } from "./cowart-workspace.mjs"
import { editorRepairs } from "./editor-sessions.mjs"
import {
  officeRelease,
  repairBoardContext,
  repairOfficeSelection,
} from "./optional-context.mjs"
import {
  repairExcalidraw,
  repairInfiniteCanvas,
  syncInfiniteCanvasVersion,
  repairOffice,
} from "./patches.mjs"

const officeSelection = (name) => [
  officeRelease(name),
  repairOfficeSelection,
  "按宿主能力显示选区操作。当前原助理中点击「引用并提问」或按 Ctrl+Enter 进入编辑框，用户确认后再发送。关闭预览后不再上报过期选区。",
]

const repairs = {
  ...editorRepairs,
  "iyw-documents@0.2.11": officeSelection("iyw-documents"),
  "iyw-presentations@0.2.11": officeSelection("iyw-presentations"),
  "iyw-spreadsheets@0.2.11": officeSelection("iyw-spreadsheets"),
  "iyw-pdf@0.2.12": officeSelection("iyw-pdf"),
  "iyw-excalidraw@0.3.10": [
    "0.3.11",
    repairBoardContext,
    "仅在宿主支持时同步当前画板上下文，避免打开、编辑和保存时出现协议错误。可引用选区或整张画板，编辑问题并确认后发送。修复重命名和导出按钮无响应。",
    { read: ["**"], write: ["**/*.excalidraw", "**/*.png", "**/*.svg"] },
  ],
  "cowart@0.1.32": [
    "0.1.33",
    repairCowartWorkspace,
    "兼容 Windows 受管运行时的项目路径。读取失败可在原页面重试。后台关闭时保存最后的改动，保存失败保留页面并提示重试。",
  ],
  "cowart@0.1.28": ["0.1.29", repairCowart],
  "infinite-canvas@0.1.25": [
    "0.1.26",
    syncInfiniteCanvasVersion,
    "修复插件安装后界面、运行服务仍显示旧版的问题，保持工作区数据与原有权限不变。",
  ],
  "infinite-canvas@0.1.22": ["0.1.23", repairInfiniteCanvas],
  "iyw-excalidraw@0.3.6": ["0.3.7", repairExcalidraw],
  "iyw-documents@0.1.0": ["0.1.1", repairOffice],
  "iyw-pdf@0.1.0": ["0.1.1", repairOffice],
  "iyw-presentations@0.1.0": ["0.1.1", repairOffice],
  "iyw-spreadsheets@0.1.0": ["0.1.1", repairOffice],
}

const [sourceArgument, outputArgument] = process.argv.slice(2)
if (!sourceArgument || !outputArgument)
  throw Error(
    "Usage: node repair.mjs <published-package> <new-output-directory>"
  )
const source = path.resolve(sourceArgument),
  output = path.resolve(outputArgument)
const relative = path.relative(source, output)
if (relative.split(path.sep)[0] !== ".." && !path.isAbsolute(relative))
  throw Error("Output must be outside the published package")
const manifest = JSON.parse(
  await readFile(path.join(source, ".iyw-plugin.json"), "utf8")
)
const repair = repairs[`${manifest.name}@${manifest.version}`]
if (!repair) throw Error("Unsupported published version")
await lstat(output).then(
  () => {
    throw Error("Output already exists")
  },
  (error) => {
    if (error.code !== "ENOENT") throw error
  }
)
await cp(source, output, { recursive: true, errorOnExist: true, force: false })
const [version, patch, changes, workspace] = repair
if (workspace) {
  const previous = manifest.permissions.workspace
  if (previous.read.length || previous.write.length)
    throw Error("Project file permissions changed. Review the input package.")
  manifest.permissions.workspace = workspace
}
await patch(output, version)
manifest.version = version
manifest.minClientVersion ||= "0.1.363"
await writeFile(
  path.join(output, ".iyw-plugin.json"),
  JSON.stringify(manifest, null, 2) + "\n"
)
const history = path.join(output, "IYW_COMPAT_CHANGES.md")
const previous = changes ? "\n" + (await readFile(history, "utf8")) : ""
const summary =
  changes ??
  "修复插件资源访问与关闭兼容，保留既有权限、依赖、许可证和市场身份。"
const review = workspace
  ? " 补充当前项目内的文件读写声明。请先保存工作，再到能力市场核对权限并确认更新。"
  : ""
await writeFile(history, `# ${version}\n\n${summary}${review}\n${previous}`)
console.log(
  JSON.stringify({
    name: manifest.name,
    version: manifest.version,
    directory: output,
  })
)
