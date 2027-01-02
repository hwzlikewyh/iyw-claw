import { createHash } from "node:crypto"
import { readFile, writeFile } from "node:fs/promises"
import path from "node:path"
import { adaptBoard } from "./diagram-reference.mjs"
import { guardOfficePanel, guardOfficeReports } from "./office-reports.mjs"
import { replaceOnce } from "./patches.mjs"

// 发行号与上游原生服务版本独立。上游快照和已发布包两条制包路径共用。
export const officeRelease = (name) =>
  name === "iyw-pdf" ? "0.2.13" : "0.2.12"

// 只修改已知的调用点。上游换了工具栏或事件处理器时，要求重新审查。
function unique(source, pattern) {
  const matches = [...source.matchAll(pattern)]
  if (matches.length !== 1) throw Error("Upstream selection controls changed")
  return matches[0]
}

function selectionActions(source) {
  const [, host, mode] = unique(
    source,
    /canAsk:!!([\w$]+)\.capabilities\?\.message,copied:[\w$]+,onAdd:\(\)=>void [\w$]+\(\),onAsk:\(\)=>([\w$]+)\("ask"\)/g
  )
  // 点击和 Ctrl+Enter 都经此入口。打开原提问框，用户确认前不发消息。
  const capability = `${host}.capabilities?.updateModelContext`
  const update = `await ${host}.app.updateModelContext(`
  const guarded = replaceOnce(
    source,
    `try{await ${host}.ready(),${update}`,
    `try{await ${host}.ready();if(!${capability})return ${host}.capabilities?.message&&${mode}("ask");${update}`
  )
  const [add, text] = unique(
    guarded,
    /\(0,[\w$]+\.jsx\)\("button",\{type:"button",className:"btn lg",title:([\w$]+)\.addToChatHint,onClick:/g
  )
  const menu = replaceOnce(guarded, add, `!!${capability}&&${add}`)
  const question = `{name:"message-circle-question",size:16}),${text}.ask]`
  return replaceOnce(
    menu,
    question,
    `{name:"message-circle-question",size:16}),${capability}?${text}.ask:${text}.askSelection]`
  )
}

export function adaptOfficeSelection(source) {
  const actions = selectionActions(guardOfficeReports(source))
  const en = replaceOnce(
    actions,
    'contextFailed:"ZCode did not accept the reference."',
    'askSelection:"Ask about selection",contextFailed:"The host did not accept the reference."'
  )
  return replaceOnce(
    en,
    String.raw`contextFailed:"ZCode \u672A\u63A5\u53D7\u8BE5\u5F15\u7528\u3002"`,
    'askSelection:"引用并提问",contextFailed:"无法添加引用，请重新选择后再试。"'
  )
}

async function adaptBundle(root, name, patch) {
  const dir = path.join(root, "source/dist/ui")
  const index = path.join(dir, "assets.json")
  const metadata = await readFile(index, "utf8")
  const { scripts, scriptBytes } = JSON.parse(metadata)
  if (scripts.at(-1) !== name) throw Error("Upstream UI asset order changed")
  const file = path.join(dir, name)
  const source = await readFile(file, "utf8")
  const result = patch(source)
  const size =
    scriptBytes + Buffer.byteLength(result) - Buffer.byteLength(source)
  const updated = replaceOnce(metadata, String(scriptBytes), String(size))
  await writeFile(file, result)
  await writeFile(index, updated)
}

export async function repairOfficeSelection(root) {
  const panel = path.join(root, "source/dist/ui/panel.html")
  const html = guardOfficePanel(await readFile(panel, "utf8"))
  await adaptBundle(root, "bundle-0.txt", adaptOfficeSelection)
  await writeFile(panel, html)
  await refreshOfficeAssets(root)
}

// 只重新计算本次替换的资源，不在修补过程中执行输入包里的程序。
async function refreshOfficeAssets(root) {
  const file = path.join(root, "port-inspection.json")
  const report = JSON.parse(await readFile(file, "utf8"))
  for (const name of ["panel.html", "assets.json", "bundle-0.txt"]) {
    const matches = report.assets.filter(({ uri }) => uri.endsWith("/" + name))
    if (matches.length !== 1) throw Error("Office resource inventory changed")
    const bytes = await readFile(path.join(root, "source/dist/ui", name))
    matches[0].bytes = bytes.length
    matches[0].sha256 = createHash("sha256").update(bytes).digest("hex")
  }
  await writeFile(file, JSON.stringify(report, null, 2) + "\n")
}

export const repairBoardContext = (root) =>
  adaptBundle(root, "bundle-6.txt", adaptBoard)
