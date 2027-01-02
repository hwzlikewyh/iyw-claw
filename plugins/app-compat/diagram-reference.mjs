import { replaceOnce } from "./patches.mjs"

// 只有用户提交对话框后才发送。用保存过的画板与选区标识引用，不附整张图或文本标签。
async function iywAskDiagram(question, reference, { app, state, t }) {
  const { document, dirty, saving } = state()
  if (
    dirty ||
    saving ||
    document?.id !== reference.documentId ||
    document.revision !== reference.revision
  ) {
    throw Error(
      t("画板已变化，请重新引用。", "Diagram changed. Select it again.")
    )
  }
  const location = {
    documentId: reference.documentId,
    revision: reference.revision,
    ...(reference.kind === "selection" && { elementIds: reference.elementIds }),
  }
  const text = `${question}\n\nExcalidraw ${JSON.stringify(location)}`
  const result = await app.sendMessage({
    role: "user",
    content: [{ type: "text", text }],
  })
  if (result?.isError) throw Error(t("消息未发送。", "Message was not sent."))
}

// 沙箱不允许导航式的表单提交。复用原来的本地操作，保留字段校验和输入法行为。
function iywDialogActions(run) {
  return {
    onClick(event) {
      if (!event.target.closest("button.primary-button:enabled")) return
      if (event.currentTarget.reportValidity()) return run(event)
    },
    onKeyDown(event) {
      if (event.key !== "Enter" || event.target.type !== "text") return
      if (event.nativeEvent.isComposing) return
      event.preventDefault()
      event.currentTarget
        .querySelector("button.primary-button:enabled")
        ?.click()
    },
  }
}

function localActions(source, id, ui) {
  const form = `(0,${ui}.jsxs)("form",{onSubmit:async `
  const end = `},children:[(0,${ui}.jsx)("h2",{id:"${id}-title"`
  const button = `id:"${id}-button",className:"primary-button"`
  let s = replaceOnce(
    source,
    form,
    form.replace("onSubmit:", "...iywDialogActions(")
  )
  s = replaceOnce(s, end, "})" + end.slice(1))
  return replaceOnce(s, button, `${button},type:"button"`)
}

// 沿用原生对话框的键盘、焦点、等待与错误处理，重命名功能保持原状。
function adaptDialog(source) {
  const open = "function Ddt({title:e,onSave:A,onClose:t,t:r}){"
  const start = source.indexOf(open)
  const end = source.indexOf("var Pi=he(lA(),1)", start)
  if (start < 0 || end <= start) throw Error("Diagram dialog changed")
  const dialog = source.slice(start, end)
  let s = replaceOnce(dialog, open, open.replace("t:r", "t:r,reference:ref"))
  s = replaceOnce(
    s,
    'id:"rename-title",className:"text-ui-base",children:',
    'id:"rename-title",className:"text-ui-base",children:ref?r("引用并提问","Ask about diagram"):'
  )
  s = replaceOnce(
    s,
    'htmlFor:"rename-input",children:',
    'htmlFor:"rename-input",children:ref?ref:'
  )
  s = replaceOnce(s, "maxLength:200,", "maxLength:ref?void 0:200,")
  s = replaceOnce(
    s,
    "children:o?r(",
    'children:ref?(o?r("发送中…","Sending…"):r("发送","Send")):o?r('
  )
  s = replaceOnce(
    s,
    "C.preventDefault(),s(!0)",
    "C.preventDefault();if(o||!u.trim())return;s(!0)"
  )
  const actions = localActions(s, "rename", "dh")
  return localActions(replaceOnce(source, dialog, actions), "export", "ms")
}

const prompt = `iywQuestion&&(0,Pi.jsx)(Ddt,{
  title:"",t:U,onClose:()=>iywSetQuestion(null),
  reference:iywQuestion.title+" · "+(iywQuestion.kind==="selection"
    ?U("已选 "+iywQuestion.elementIds.length+" 个图形",iywQuestion.elementIds.length+" selected")
    :U("整张画板","Entire diagram")),
  onSave:value=>iywAskDiagram(value,iywQuestion,{app:P0().app,state:T.state,t:U})
}),`

export function adaptBoard(source) {
  const hook = "function _kr(){"
  let code = replaceOnce(
    adaptDialog(source),
    hook,
    `${iywDialogActions.toString()}
${iywAskDiagram.toString()}\n${hook}
      const [iywQuestion,iywSetQuestion]=tu.useState(null);
      const iywCaps=P0().app.getHostCapabilities();
      const iywReference=!!iywCaps?.updateModelContext,iywAsk=!!iywCaps?.message;`
  )
  // 自动同步与用户主动引用是两条独立路径。宿主不支持时不显示已添加。
  const update = "let Qe=f.current.then(()=>P0().updateModelContext("
  code = replaceOnce(
    code,
    `G=se=>{${update}`,
    `G=se=>{if(!P0().app.getHostCapabilities()?.updateModelContext)return Promise.resolve();${update}`
  )
  code = replaceOnce(
    code,
    ";await G(ke),v(U(",
    ";if(!iywReference)return iywAsk&&iywSetQuestion(ke);await G(ke),v(U("
  )
  code = replaceOnce(
    code,
    "},Ae=y?U(",
    '},Ae=!iywReference?U("引用并提问","Ask about diagram"):y?U('
  )
  code = replaceOnce(
    code,
    'id:"reference-selection",disabled:!A||t',
    'id:"reference-selection",hidden:!r,disabled:!A||t||!r'
  )
  code = replaceOnce(
    code,
    "referenceLabel:Ae,t:U,",
    "referenceLabel:iywReference||iywAsk?Ae:null,t:U,"
  )
  code = replaceOnce(
    code,
    "label:Ae,disabled:!a.document||x,",
    "label:Ae,disabled:!a.document||x||!(iywReference||iywAsk),"
  )
  const rename = "h&&(0,Pi.jsx)(Ddt,{title:h.title,"
  return replaceOnce(code, rename, prompt + rename)
}
