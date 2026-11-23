"use client"

import { useEffect, useState } from "react"
import { getFolder } from "@/lib/api"
import { WorkspaceFilePreview, type PreviewState } from "@/components/message/workspace-file-preview"
import { loadWorkspaceFilePreview, revokeWorkspacePreviewResource } from "@/components/message/workspace-file-preview-loader"

export function NativeWorkspacePreview({ folderId, path }: { folderId: number; path: string }) {
  const [file, setFile] = useState<{root: string; state: PreviewState}>({ root: "", state: { status: "loading", path } })
  useEffect(() => {
    let active = true
    let loaded: PreviewState | undefined
    async function open() {
      if (!Number.isSafeInteger(folderId) || folderId < 1 || !path || /^[/\\]|^[A-Za-z]:|(?:^|[/\\])\.\.(?:[/\\]|$)/.test(path)) throw new Error("无效的工作区文件")
      const folder = await getFolder(folderId)
      if (!active) return
      loaded = await loadWorkspaceFilePreview(folder.path, path, {renderMarkdown:true, renderHtml:true, renderPdf:true})
      if (active) setFile({root:folder.path,state:loaded})
      else revokeWorkspacePreviewResource(loaded)
    }
    void open().catch(error => {
      if (active) setFile({root:"",state:{status:"error",path,message:error instanceof Error ? error.message : "无法打开文件"}})
    })
    return () => { active = false; if (loaded) revokeWorkspacePreviewResource(loaded) }
  }, [folderId,path])
  return <WorkspaceFilePreview rootPath={file.root} state={file.state}/>
}
