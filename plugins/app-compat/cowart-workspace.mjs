import { createHash } from "node:crypto"
import { readFile, writeFile } from "node:fs/promises"
import path from "node:path"
import { replaceOnce } from "./patches.mjs"

// 受管 Node 24.20 的 JS realpathSync 无法遍历 Windows 扩展路径。使用系统解析，
// 比较前统一路径表示，后续文件访问始终从宿主的项目根重新构建。
function workspace(source) {
  const updated = replaceOnce(
    source,
    `function fB(t={}) {
  if (!process.env.IYW_WORKSPACE_DIR) throw Error("缺少原助理项目目录")
  const projectDir = iywRealPath(process.env.IYW_WORKSPACE_DIR)
  const root = iywPath.join(projectDir,"canvas")
  const canvasDir = iywPath.resolve(projectDir, mn(t.canvasDir) || "canvas")
  if (t.projectDir && iywPath.relative(projectDir, iywPath.resolve(projectDir,t.projectDir))) throw Error("画布与当前项目不符")
  const child = iywPath.relative(root,canvasDir)
  if (iywPath.isAbsolute(child) || child.split(iywPath.sep).includes("..")) throw Error("仅能打开当前项目内的画布")
`,
    `function iywRelative(base, input) {
  const target = iywPath.resolve(base, input)
  return iywPath.relative(iywPath.toNamespacedPath(base), iywPath.toNamespacedPath(target))
}
function fB(t={}) {
  if (!process.env.IYW_WORKSPACE_DIR) throw Error("缺少原助理项目目录")
  const projectDir = iywRealPath.native(process.env.IYW_WORKSPACE_DIR)
  if (t.projectDir && iywRelative(projectDir, t.projectDir)) throw Error("画布与当前项目不符")
  const root = iywPath.join(projectDir, "canvas")
  const child = iywRelative(root, iywPath.resolve(projectDir, mn(t.canvasDir) || "canvas"))
  if (iywPath.isAbsolute(child) || child.split(iywPath.sep).includes("..")) throw Error("仅能打开当前项目内的画布")
  const canvasDir = iywPath.join(root, child)
`
  )
  return replaceOnce(
    updated,
    "iywRealPath(folder)",
    "iywRealPath.native(folder)"
  )
}

const loading = `function iywReadFailure(error) {
  const message = String(error?.message || "")
  if (/画布目录不可重定向|画布与当前项目不符|仅能打开当前项目内的画布/.test(message))
    return "请确认 canvas 是当前项目内的普通文件夹。"
  if (/EACCES|EPERM|permission|unauthorized|not authorized/i.test(message))
    return "请检查项目文件夹的读取权限和插件授权。"
  if (/ENOENT|ENOTDIR|EISDIR|缺少原助理项目目录/.test(message))
    return "项目路径不可用。请确认项目文件夹仍在原位置。"
  if (/JSON|snapshot|corrupt/i.test(message))
    return "画布数据不完整，请检查项目中的画布文件。原文件已保留。"
  return "请稍后重试。若仍无法读取，请从当前项目重新打开画布。"
}
function s7t(){
  const [iywFailed,iywSetFailed]=f.useState(false);
  const [iywBusy,iywSetBusy]=f.useState(false);
  async function iywSaveAgain(){
    iywSetBusy(true);
    try { await window.__cowartFlush() }
    catch { iywSetFailed(true) }
    finally { iywSetBusy(false) }
  }
  const [iywAttempt,iywRetry]=f.useState(0);
  const[i,t]=f.useState(),[e,n]=f.useState(),[s,o]=f.useState(null),[l,a]=f.useState([]);
  function iywReload(){ t(undefined); n(undefined); o(null); iywRetry(count=>count+1) }
  f.useEffect(()=>{
    const g=new AbortController;
    async function C(){
      try {
        const d=await _Qt(g.signal);
        if(g.signal.aborted)return;
        if(d.snapshot===undefined)throw Error("Missing snapshot");
        const h=Srt(d.snapshot);
        if(d.snapshot!==null&&!h.snapshot)throw Error("Invalid snapshot");
        t(h.snapshot);a(h.skippedRecords);n(d.viewState??null);
      }catch(d){
        if(g.signal.aborted)return;
        o(iywReadFailure(d));t(null);n(null);
      }
    }
    C();return ()=>g.abort();
  },[iywAttempt]);`

const failed = `p.jsxs("main",{className:"cowart-status iyw-unavailable",role:"alert",children:[
  p.jsx("strong",{children:"无法打开画布"}),
  p.jsx("span",{children:s}),
  p.jsx("button",{type:"button",onClick:iywReload,children:"重新读取"})
]})`
const style = `.cowart-status.iyw-unavailable{align-content:center;gap:10px;box-sizing:border-box;padding:24px;text-align:center;font:14px/1.6 system-ui,sans-serif}
.iyw-unavailable strong{font-weight:600;font-size:18px;color:#172335}
.iyw-unsaved{position:absolute;top:56px;left:50%;transform:translateX(-50%);z-index:10000;display:flex;align-items:center;flex-wrap:wrap;justify-content:center;gap:8px;width:max-content;max-width:calc(100% - 48px);border:1px solid #eac98f;border-radius:10px;background:#fff9eb;color:#663d12;font:14px/1.5 system-ui,sans-serif;padding:6px 10px}
.iyw-unsaved button{font:inherit;background:#fff;border:1px solid #bd985a;color:inherit;cursor:pointer;border-radius:6px;padding:6px 12px}
.iyw-unsaved button:disabled{cursor:wait;opacity:.68}
.iyw-unavailable span{max-width:30em;text-wrap:balance}
.iyw-unavailable button{font:inherit;font-weight:500;color:#fff;cursor:pointer;background:#245aba;border:0;border-radius:8px;margin-top:8px;padding:9px 20px}
.iyw-unavailable button:hover{background:#184996}
.iyw-unavailable button:focus-visible{outline:3px solid #72a5fb;outline-offset:3px}
@media(prefers-color-scheme:dark){.cowart-status.iyw-unavailable{background:#20242c;color:#c3ccdb}.iyw-unavailable strong{color:#fff}}`

// 0.1.32 的画布存储按帧派发变更，后台标签没有动画帧。关闭前主动提交变更，
// 保存失败保留编辑，用户重试前不再循环写盘。沿用原图像删除确认与保护参数。
const save = `let iywSave = null, iywBlocked = false;
const iywDebounce = 500;
function M() {
  Q+=1; P=true;
  window.clearTimeout(z); window.clearTimeout(w);
  if (q) D=true;
  else if (!iywBlocked) z=window.setTimeout(lt,iywDebounce);
}
function lt(strict=false) {
  if (!iywSave && P) iywSave=iywPersist().finally(()=>{iywSave=null});
  return strict ? iywSave : iywSave?.catch(()=>{});
}
async function iywPersist() {
  q=true;
  const revision=Q, deletes=Array.from(H);
  try {
    const result=await tR(g.store.getStoreSnapshot(),{
      protectImageRecords:true, acknowledgedImageShapeDeletes:deletes
    });
    if(result?.ok!==true)throw Error("画布尚未确认保存");
    for(const id of deletes)H.delete(id);
    P=Q!==revision || D;
    iywBlocked=false;iywSetFailed(false);
  } catch {
    iywBlocked=true;iywSetFailed(true);
    throw Error("画布尚未保存，请保留页面并重试");
  } finally {
    q=false;D=false;
    if(P&&!iywBlocked)z=window.setTimeout(lt,iywDebounce);
  }
}
window.__cowartFlush = async () => {
  document.activeElement?.blur();
  await Promise.all([...zS.values()].map(editor=>editor.flush()));
  for (;;) {
    g.store._flushHistory();
    window.clearTimeout(z);
    if(!P&&!iywSave)return;
    await lt(true);
  }
};`

const unsaved = `iywFailed && p.jsxs("aside",{role:"alert",className:"iyw-unsaved",children:[
  p.jsx("span",{children:"画布尚未保存，请保留此页。"}),
  p.jsx("button",{type:"button",onClick:iywSaveAgain,disabled:iywBusy,children:iywBusy?"保存中…":"重新保存"})
]}),`

function persistence(html) {
  const start = html.indexOf("let iywSave = null;")
  const poll = "async function Ct(){E?.abort();"
  const end = html.indexOf(poll, start)
  const original = html.slice(start, end)
  const digest = createHash("sha256").update(original).digest("hex")
  if (
    digest !==
      "91373a4d3b92b5d59b82bd0f7bcfd6ee61244d466681b1d4f4fea9359219de51" ||
    !html.includes("_flushHistory(){if(this.historyAccumulator.hasChanges())")
  )
    throw Error("Cowart save lifecycle changed")
  const patched = replaceOnce(html, original, save)
  const guarded = replaceOnce(patched, poll, poll + "if(P||q)return;")
  const notice = "p.jsx(o7t,{records:l})"
  return replaceOnce(guarded, notice, unsaved + notice)
}

// 0.1.32 的两份中文资源仍缺分页上限和分页列表的无障碍名称。
function pageMenu(html) {
  const translations = [
    ["ZBt", "创建新页面", "已达到页面数量上限", "调整页面列表大小"],
    ["SBt", "建立新頁面", "已達頁面數量上限", "調整頁面清單大小"],
  ]
  for (const [name, create, limit, resize] of translations) {
    const prefix = `${name}="data:application/json;base64,`
    const data = html.split(prefix)[1]?.split('"', 1)[0]
    if (!data) throw Error("Cowart translation resource changed")
    const messages = JSON.parse(Buffer.from(data, "base64").toString("utf8"))
    if (
      messages["page-menu.create-new-page"] !== create ||
      "page-menu.max-pages-reached" in messages ||
      "page-menu.resize" in messages
    )
      throw Error("Cowart page menu changed")
    messages["page-menu.max-pages-reached"] = limit
    messages["page-menu.resize"] = resize
    const encoded = Buffer.from(JSON.stringify(messages)).toString("base64")
    html = replaceOnce(html, prefix + data, prefix + encoded)
  }
  return html
}

function screen(html) {
  const opening =
    'function s7t(){const[i,t]=f.useState(),[e,n]=f.useState(),[s,o]=f.useState(null),[l,a]=f.useState([]);f.useEffect(()=>{const g=new AbortController;async function C(){try{const d=await _Qt(g.signal),h=Srt(d.snapshot);t(h.snapshot),a(h.skippedRecords),n(d.viewState??null)}catch(d){if(d.name==="AbortError")return;o(d),t(null),n(null)}}return C(),()=>g.abort()},[]);'
  const error =
    'p.jsx("main",{className:"cowart-status","aria-live":"polite",children:"暂时无法读取画布，请核对项目目录和插件授权后重新打开。"})'
  const withRetry = replaceOnce(
    replaceOnce(html, opening, loading),
    error,
    failed
  )
  return replaceOnce(
    withRetry,
    ".cowart-toolbar-divider{",
    style + "\n.cowart-toolbar-divider{"
  )
}

export async function repairCowartWorkspace(root) {
  const generated = path.join(root, "mcp/generated")
  const runtime = path.join(generated, "cowart-mcp.mjs")
  const widget = path.join(generated, "cowart-widget.html")
  const server = workspace(await readFile(runtime, "utf8"))
  const page = persistence(screen(pageMenu(await readFile(widget, "utf8"))))
  await writeFile(runtime, server)
  await writeFile(widget, page)
}
