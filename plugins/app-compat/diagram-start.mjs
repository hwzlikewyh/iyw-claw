import { readFile, writeFile } from "node:fs/promises"
import path from "node:path"
import { replaceOnce } from "./patches.mjs"

// 通过现有 React 组件和保存队列操作。没有主动选择时不创建或打开文档。
function IywBoardStart({ ui, t, busy, documents, create, open, upload }) {
  const { jsx, jsxs } = ui
  const button = (text, click, kind) =>
    jsx("button", {
      className: kind,
      type: "button",
      onClick: click,
      disabled: busy,
      children: text,
    })
  const entries = documents.map(({ id, title }) =>
    jsx(
      "button",
      {
        type: "button",
        title,
        disabled: busy,
        onClick: () => open(id),
        children: jsx("span", { children: title }),
      },
      id
    )
  )
  const heading = t("项目白板", "Project diagrams")
  return jsx("section", {
    className: "iyw-start",
    "aria-label": heading,
    children: jsxs("div", {
      className: "iyw-shelf",
      children: [
        jsx("div", { "aria-hidden": true, className: "iyw-sketch" }),
        jsx("h2", { children: heading }),
        jsxs("div", {
          className: "iyw-actions",
          children: [
            button(t("新建画板", "New diagram"), create, "iyw-new"),
            button(t("导入文件", "Import file"), upload, "iyw-import"),
          ],
        }),
        entries.length
          ? jsx("div", { className: "iyw-boards", children: entries })
          : null,
      ],
    }),
  })
}

const style = `
.canvas-host:has(.iyw-start) > .excalidraw {visibility:hidden; pointer-events:none}
.iyw-start {position:absolute; inset:0; z-index:1; display:grid; place-items:center; overflow:auto; padding:24px 16px; color:var(--color-foreground); background-color:var(--color-background); background-image:radial-gradient(circle at 1px 1px,color-mix(in srgb,var(--color-foreground) 9%,transparent) 1px,transparent 1.25px); background-size:20px 20px}
.iyw-shelf {width:min(100%,420px); min-width:0; display:grid; grid-template-columns:minmax(0,1fr); justify-items:center; gap:18px; text-align:center; margin:auto; padding:20px 0}
.iyw-sketch {position:relative; width:50px; height:40px}
.iyw-sketch:before,.iyw-sketch:after {content:""; position:absolute; inset:3px 14px 5px 0; border:2px solid #6965db; border-radius:7px 9px 6px 7px; transform:rotate(-12deg); background:#dfdeff}
.iyw-sketch:after {inset:11px 0 0 19px; border-radius:48%; border-color:#217462; background:#aff0d8eb; transform:rotate(14deg)}
.iyw-shelf h2 {margin:0; font-size:23px; letter-spacing:-.02em; font-weight:600}
.iyw-actions {display:flex; gap:10px; justify-content:center; flex-wrap:wrap}
.iyw-shelf button {font:inherit; display:flex; gap:9px; align-items:center; border:1px solid var(--color-border); background:var(--color-background); color:inherit; padding:9px 16px; border-radius:9px}
.iyw-shelf button:hover:not(:disabled) {background:var(--color-menu-hover)}
.iyw-shelf .iyw-new {border-color:transparent; background:#5853bc; color:white; font-weight:500}
.iyw-new:before {content:""; width:14px; height:14px; background:linear-gradient(currentColor,currentColor) center/100% 1.5px no-repeat,linear-gradient(currentColor,currentColor) center/1.5px 100% no-repeat}
.iyw-shelf .iyw-new:hover:not(:disabled) {background:#4742a5}
.iyw-boards {margin-top:9px; width:100%; min-width:0; max-height:min(240px,40vh); overflow:auto; border:1px solid var(--color-border); border-radius:13px; background:var(--color-background); padding:5px}
.iyw-boards button {width:100%; text-align:start; border:none; padding:11px 13px}
.iyw-boards button:before {content:""; width:15px; height:13px; border:1.5px solid var(--color-foreground-subtle); border-radius:3px; flex:none}
.iyw-boards span {overflow:hidden; white-space:nowrap; text-overflow:ellipsis}
.iyw-boards button:after {content:""; margin-left:auto; width:6px; height:6px; border:solid var(--color-foreground-subtle); border-width:1px 1px 0 0; transform:rotate(45deg); flex:none}
.diagram-app:has(.iyw-start) :is(#new-document-shortcut,#open-export,#save-status) {display:none}
`

export async function boardStart(dir) {
  const assets = path.join(dir, "assets.json")
  const meta = JSON.parse(await readFile(assets, "utf8"))
  const last = "bundle-6.txt"
  if (meta.scripts.at(-1) !== last) throw Error("Excalidraw bundle changed")
  const file = path.join(dir, last),
    css = path.join(dir, "panel.css")
  const source = await readFile(file, "utf8")
  const start = "(0,Pi.jsx)(ydt,{canvasRef:A,menu:r,label:Ae,"
  const render =
    "!a.document&&(0,Pi.jsx)(IywBoardStart,{ui:Pi,t:U,busy:x,documents:j,create:()=>void H(()=>q()),open:id=>void H(()=>T.open(id)),upload:()=>N.current?.click()}),"
  const anchor = "function _kr("
  // 画板文件由保存队列写入。最近标签只在宿主支持会话状态时同步。
  const adapted = replaceOnce(
    source,
    "m.current.then(()=>P0().setWidgetState(Qe))",
    'm.current.then(()=>P0().app.getHostCapabilities()?.experimental?.["zcode/widgetState"]?P0().setWidgetState(Qe):void 0)'
  )
  const code = replaceOnce(
    replaceOnce(adapted, anchor, IywBoardStart.toString() + "\n" + anchor),
    start,
    render + start
  )
  meta.scriptBytes += Buffer.byteLength(code) - Buffer.byteLength(source)
  const styles = (await readFile(css, "utf8")) + style
  meta.cssBytes = Buffer.byteLength(styles)
  await writeFile(file, code)
  await writeFile(css, styles)
  await writeFile(assets, JSON.stringify(meta, null, 2) + "\n")
}
