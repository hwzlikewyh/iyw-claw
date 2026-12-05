"use client"

import { useEffect, useRef, useState } from "react"
import { deleteConversation, getFolderConversation, updateConversationTitle } from "@/lib/api"
import type { DbConversationDetail } from "@/lib/types"
import { formatConversationTitle } from "@/lib/conversation-title"
import { AutomationsPage } from "@/components/automations/automations-page"
import { useAutomationsView } from "@/contexts/automations-view-context"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { SessionDetailsDialog } from "./session-details-dialog"
import { ConversationMessageSearchDialog } from "./conversation-message-search-dialog"
import { loadConversationMenuHistory } from "./conversation-menu-data"
import { useConversationExportLabels } from "./conversation-menu-labels"

type Props = { id: number; action: string; view: string }

function notify(view: string, action: string, content = "") {
  const ipc = (window as Window & { ipc?: {postMessage(value: string): void} }).ipc
  if (!ipc) throw Error("工作台窗口连接已关闭")
  ipc.postMessage(JSON.stringify({ view, action, content }))
}

function Automation({id}: {id: number}) {
  const {requestCreateFromConversation} = useAutomationsView()
  useEffect(() => { requestCreateFromConversation(id) }, [id,requestCreateFromConversation])
  return <AutomationsPage />
}

export function NativeSessionAction({id, action, view}: Props) {
  const labels = useConversationExportLabels()
  const [detail, setDetail] = useState<DbConversationDetail | null>(null)
  const [title, setTitle] = useState("")
  const [error, setError] = useState("")
  const [busy, setBusy] = useState(false)
  const [revision, setRevision] = useState(0)
  const working = useRef(false)
  const exporting = ["copy-content", "markdown", "html"].includes(action)
  useEffect(() => {
    const controller = new AbortController()
    const read = exporting ? loadConversationMenuHistory(id,controller.signal) : getFolderConversation(id)
    read.then(data => {
      if (controller.signal.aborted) return
      setDetail(data)
      setTitle(formatConversationTitle(data.summary.title))
    }).catch(e => { if (!controller.signal.aborted) setError(String(e)) })
    return () => controller.abort()
  }, [id, exporting, revision])
  const close = () => notify(view, "close")
  async function perform() {
    if (working.current || !detail) return
    working.current = true
    setBusy(true)
    setError("")
    try {
      if (action === "rename") await updateConversationTitle(id,title.trim())
      else if (action === "delete") await deleteConversation(id)
      else {
        const {formatConversationMarkdown,buildHtmlDocument} = await import("@/lib/export-conversation")
        const data = { summary:detail.summary, turns:detail.turns, sessionStats:detail.session_stats, labels }
        notify(view, action, action === "html" ? buildHtmlDocument(data) : formatConversationMarkdown(data))
        return
      }
      notify(view,"changed")
    } catch(e) { setError(String(e)) }
    finally { working.current = false; setBusy(false) }
  }
  if (!detail) return <div className="p-5 text-sm" role="status">{error || "正在读取会话…"}{error && <Button onClick={()=>{setError("");setRevision(v=>v+1)}}>重试</Button>}</div>
  if (action === "automation") return <Automation id={id}/>
  if (action === "search") return <ConversationMessageSearchDialog summary={detail.summary} onOpenChange={open=>{if(!open)close()}}/>
  if (action === "details") return <SessionDetailsDialog open summary={detail.summary} stats={detail.session_stats} onOpenChange={open=>{if(!open)close()}}/>
  const submit = ({rename:"保存",delete:"确认删除","copy-content":"复制内容",markdown:"保存 Markdown",html:"保存 HTML"} as Record<string,string>)[action]
  return <form className="mx-auto grid max-w-xl gap-4 p-6" onSubmit={e=>{e.preventDefault(); void perform()}}>
    {action === "rename" ? <Input aria-label="会话标题" autoFocus value={title} onChange={e=>setTitle(e.target.value)}/> :
      <p className="text-sm">{action === "delete" ? `删除「${title || "未命名会话"}」？此操作不可撤销。` : title || "未命名会话"}</p>}
    {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
    <div className="flex justify-end gap-2"><Button type="button" variant="outline" onClick={close}>取消</Button>
      <Button variant={action==="delete"?"destructive":"default"} disabled={busy || !submit || (action==="rename" && !title.trim())}>{submit}</Button></div>
  </form>
}
