import { readFile, writeFile } from "node:fs/promises"
import path from "node:path"
import { replaceOnce } from "./patches.mjs"

// 宿主隐藏面板时画布的布局尺寸为零。保留上次有效视口，避免将极小缩放写入项目。
function iywKeepCanvasSize() {
  const canvas = document.querySelector("#craft-stage canvas")
  const valid = ({ target, contentRect }) =>
    target !== canvas || (contentRect.width > 0 && contentRect.height > 0)
  window.ResizeObserver = class extends window.ResizeObserver {
    constructor(callback) {
      super((entries, observer) => {
        const sizes = entries.filter(valid)
        if (sizes.length) callback.call(observer, sizes, observer)
      })
    }
  }
}

// 后台 iframe 的动画帧会暂停。只在启动和有命令执行时兜底，空闲页面不设定时器。
function iywEditorFrames() {
  const request = window.requestAnimationFrame.bind(window)
  const cancel = window.cancelAnimationFrame.bind(window)
  const pending = new Map()
  const stallMs = 120
  let timer,
    lastFrame = performance.now()
  window.requestAnimationFrame = (callback) => {
    const id = request((time) => {
      if (!pending.delete(id)) return
      lastFrame = performance.now()
      callback.call(window, time)
    })
    pending.set(id, callback)
    return id
  }
  window.cancelAnimationFrame = (id) => {
    pending.delete(id)
    cancel(id)
  }
  function resume() {
    const now = performance.now()
    if (now - lastFrame < stallMs) return
    lastFrame = now
    for (const [id, callback] of [...pending]) {
      if (!pending.delete(id)) continue
      cancel(id)
      callback.call(window, now)
    }
  }
  return (active) => {
    clearInterval(timer)
    if (active) timer = setInterval(resume, stallMs)
  }
}

// 空轮询可随正常解绑结束。队列还有命令或正在准备输入时保留原连接。
function editorServer(source) {
  const wake = "          };\n        });\n      }\n      "
  const ready =
    "const item = [...this.requests.values()].find((value) => !value.dispatched);"
  const check = source.includes(wake + "this.check(token);")
    ? "this.check(token);"
    : 'if (token !== this.token) throw new Error("Editor connection expired; reopen the panel");'
  const next = replaceOnce(
    source,
    wake + check + "\n      " + ready,
    wake +
      "if (this.token === null) return null;\n      " +
      check +
      "\n      " +
      ready
  )
  return replaceOnce(
    next,
    "    bridge.close();\n    outputs.clear();",
    `    if (bridge.preparing || bridge.requests.size)
      throw Error("编辑器仍在处理命令，请等操作完成后再关闭。")
    bridge.close();
    outputs.clear();`
  )
}

// 引擎生成打包工程。提交前统一文件名，分片写入完成时再次防止同名覆盖。
function soundServer(source) {
  const start = "    add(tool, async (args, extra) => {"
  const header = 'import { parse as iywSessionPath } from "node:path";\n'
  let code = replaceOnce(
    source,
    start,
    start +
      `
      if (tool.name === "save_session" && args.path !== undefined) {
        const { base, ext } = iywSessionPath(args.path);
        if (!base.trim() || base === "." || base === ".." || !args.path.endsWith(base))
          throw Error("请指定有效的工程文件名。");
        args = { ...args, path: args.path.slice(0, args.path.length - ext.length) + ".scraftz" };
      }`
  )
  const message = "已有同名工程，请换名或确认替换。"
  const existing = "            if (info?.isDirectory()) {"
  code = replaceOnce(
    code,
    existing,
    `            if (tool.name === "save_session" && args.path === path && info?.isFile() && args.replace !== true)
              throw Error("${message}");
${existing}`
  )
  code = replaceOnce(
    code,
    'const exclusive = name2 === "photocraft" &&',
    `const exclusive = (active.request.name === "save_session" &&
        !!active.request.arguments.path && active.request.arguments.replace !== true) ||
        name2 === "photocraft" &&`
  )
  return (
    header +
    replaceOnce(
      code,
      "if (exclusive) await link(temp, target);",
      `if (exclusive) await link(temp, target).catch(error => {
      if (error.code === "EEXIST") throw Error("${message}");
      throw error;
    });`
    )
  )
}

const originalDetach =
  'Po=!0,xo&&await tt.callServerTool({name:"_editor_detach",arguments:{token:xo}}).catch(()=>{});'
const release = `;(${iywKeepCanvasSize.toString()})();
const iywFrames = (${iywEditorFrames.toString()})();
let iywReleasing, iywWorking = false;
function iywRequireIdle() {
  if (iywWorking) throw Error(zt("编辑器正忙，请等操作完成后再关闭。","Wait for the current operation to finish before closing."));
}
async function iywAttach(send) {
  iywWorking = true;
  try { return await send() } finally { iywWorking = false }
}
async function iywRelease() {
  iywRequireIdle();
  if (xo) {
    iywReleasing = Ld("_editor_detach",{token:xo});
    try { await iywReleasing } finally { iywReleasing = null }
  }
  Po = true;
  iywFrames(false);
}
`

function editorClose(panel, storage) {
  const flush = storage ? "await iywStorage?.flush();" : ""
  const exit = storage
    ? "iywRequireIdle();if (iywStorage) await iywStorage.flush(iywRelease); else await iywRelease();"
    : "await iywRelease();"
  return replaceOnce(
    panel,
    "tt.onteardown=async()=>{" + flush + originalDetach,
    release +
      `tt.onteardown=async()=>{
      ${exit}`
  )
}

// 连接已由服务端占用、面板还没收到令牌时，关闭会遗留无法解绑的连接。
// 带偏好存储的页面可循环等待另一个实例关闭。只保护每次实际连接，不阻止取消等待。
function guardAttach(page, storage) {
  if (!storage)
    return replaceOnce(
      page,
      'let t=await Ld("_editor_attach",{});',
      'let t=await iywAttach(()=>Ld("_editor_attach",{}));'
    )
  const call =
    'tt.callServerTool(request,{timeout:request.name==="_iyw_user_menu"?32e4:3e4})'
  return replaceOnce(
    page,
    call,
    'request.name==="_editor_attach"?iywAttach(()=>' + call + "): " + call
  )
}

function editorPanel(panel, storage) {
  let page = editorClose(panel, storage)
  page = replaceOnce(
    page,
    "async function $C(){",
    "async function $C(){if(Po)return;"
  )
  page = guardAttach(page, storage)
  const poll = 'let{request:n}=await Ld("_editor_poll",{token:xo});'
  page = replaceOnce(
    page,
    poll + "if(!n)continue;",
    `${poll}if(!n){if(iywReleasing)await iywReleasing.catch(()=>{});continue}
    iywWorking=true;iywFrames(true);try{`
  )
  const reply = 'await Ld("_editor_reply",{token:xo,id:n.id,result:i})'
  page = replaceOnce(
    page,
    reply,
    reply + "}finally{iywWorking=false;iywFrames(false)}"
  )
  return replaceOnce(
    page,
    "yC().then($C).catch(e=>{Eo.error=e.message,en(e)});",
    "iywFrames(true);yC().finally(()=>iywFrames(false)).then($C).catch(e=>{if(!Po){Eo.error=e.message;en(e)}});"
  )
}

async function adaptStorage(dist) {
  const file = path.join(dist, "storage-adapter.mjs")
  const source = await readFile(file, "utf8")
  const flush =
    "async flush(){await i?.pause();try{await n?.flush(),await o.flush(),await r.flush()}"
  const updated = replaceOnce(
    source,
    flush,
    "async flush(release){await i?.pause();try{await n?.flush(),await o.flush(),await r.flush(),await release?.()}"
  )
  await writeFile(file, updated)
}

async function repairEditor(root) {
  const { name } = JSON.parse(
    await readFile(path.join(root, ".iyw-plugin.json"), "utf8")
  )
  const storage = ["iyw-image-editor", "iyw-pdfcraft"].includes(name)
  const dist = path.join(root, "source/dist")
  const runtime = path.join(dist, "server.mjs"),
    panel = path.join(dist, "panel.html")
  const source = editorServer(await readFile(runtime, "utf8"))
  const html = editorPanel(await readFile(panel, "utf8"), storage)
  if (storage) await adaptStorage(dist)
  await writeFile(
    runtime,
    name === "iyw-soundcraft" ? soundServer(source) : source
  )
  await writeFile(panel, html)
}

const craft = [
  "cadcraft",
  "deckcraft",
  "designcraft",
  "gridcraft",
  "soundcraft",
  "vectorcraft",
  "wordcraft",
]
const summary =
  "支持后台项目继续处理编辑指令，隐藏时保留有效的画布尺寸。处理期间保留工作页，关闭时等待解绑确认。保留原有显式保存和导出方式。"
export const editorRepairs = Object.fromEntries(
  [...craft, "image-editor", "pdfcraft"].map((name) => {
    const [from, version] = craft.includes(name)
      ? ["0.2.8", "0.2.9"]
      : ["0.1.2", "0.1.3"]
    const sound =
      name === "soundcraft"
        ? "音频工程保存后按实际 .scraftz 路径重开，另存同名文件时需明确允许替换。"
        : ""
    // 七个旧编辑器从当前项目任意相对路径打开、导入和另存，沿用图像与 PDF 编辑器的声明。
    const workspace = craft.includes(name)
      ? { read: ["**"], write: ["**"] }
      : undefined
    return [
      `iyw-${name}@${from}`,
      [version, repairEditor, summary + sound, workspace],
    ]
  })
)
