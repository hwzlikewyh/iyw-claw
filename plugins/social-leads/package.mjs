import { execFileSync } from "node:child_process"
import { readFile, writeFile } from "node:fs/promises"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"

const root = dirname(fileURLToPath(import.meta.url))
const authorTools = resolve(root, "../../src-tauri/experts/skills/plugin-creator/scripts")
const [, , parent, minimum] = process.argv
if (!parent) throw Error("请提供未使用的输出目录，可选第二个参数为已核验的最低客户端版本")
const options = ["--source", join(root, "source"), "--output", resolve(parent)]
if (minimum) options.push("--min-client-version", minimum)
const run = (name, args) => execFileSync(process.execPath, [join(authorTools, name), ...args], {
  windowsHide: true, stdio: "inherit",
})
run("import-native-plugin.mjs", options)
const output = resolve(parent, "iyw-social-leads")
const file = join(output, ".iyw-plugin.json")
const manifest = JSON.parse(await readFile(file, "utf8"))
const pages = manifest.components.apps
if (pages.length !== 1 || pages[0].resourceUri !== "ui://social-leads/inbox.html") throw Error("线索页面声明与运行时不符")
// 沿用已发行的页面键，保留固定项、会话和采集授权校验。打开方式由宿主管理。
pages[0].key = "workbench-single-window-inbox"
await writeFile(file, JSON.stringify(manifest, null, 2) + "\n")
run("validate_plugin_preparation.mjs", [output])
