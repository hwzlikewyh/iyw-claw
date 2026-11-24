import fs from "node:fs"
import path from "node:path"
import vm from "node:vm"
import { createRequire } from "node:module"
import { fileURLToPath } from "node:url"

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")
const require = createRequire(path.join(root, "package.json"))
const ts = require("typescript")
function load(relative, imports, tail = "") {
  const source = fs.readFileSync(path.join(root, relative), "utf8")
  const code = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
  }).outputText
  const exports = {}
  vm.runInNewContext(code + tail, { exports, require: (name) => {
    if (!(name in imports)) throw new Error("Unmapped import: " + name)
    return imports[name]
  } })
  return exports
}
// 只导出原版 PROFILES 明确列出的内置 Agent；自定义 Agent 使用实时快照。
const profiles = load("src/lib/agent-control-profiles.ts", {
  "@/lib/types": { isCustomAgentType: () => false },
}, "\nexports.keys = Object.keys(PROFILES);")
const automatic = load("src/lib/automatic-agent-mode.ts", {
  "@/lib/agent-modes": { getAgentModeState: profiles.getStaticAgentModeState },
})
const entries = Object.fromEntries(profiles.keys.map((agent) => [agent, {
  modes: profiles.getStaticAgentModeState(agent).available_modes,
  defaultMode: automatic.automaticAgentMode(agent)?.id ?? null,
  settings: profiles.getStaticAgentConfigOptions(agent, {}).map((option) => ({
    id: option.id, label: option.name, current: option.kind.current_value,
    options: option.kind.options.map((v) => ({ id: v.value, name: v.name, description: v.description })),
  })),
  ...profiles.getAgentModelBehaviorIds(agent),
}]))
const output = JSON.stringify(entries) + "\n"
const target = path.join(root, "desktop-gpui/assets/agent-controls.json")
if (process.argv.includes("--check")) {
  if (fs.readFileSync(target, "utf8") !== output) throw new Error("Native Agent controls are stale")
  console.log("Native Agent controls match the original frontend")
} else {
  fs.writeFileSync(target, output)
  console.log("Synchronized " + profiles.keys.length + " Agent control profiles")
}
