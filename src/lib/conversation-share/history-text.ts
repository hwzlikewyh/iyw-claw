import { parseUserMessageSegments } from "@/components/message/user-message-segments"
import { extractUserResourcesFromText } from "@/lib/adapters/ai-elements-adapter"
import { knowledgeSourceKind } from "@/lib/knowledge-source-display"
import { fileUriToPath } from "@/lib/reference-link"

export type ShareCatalog = ReadonlyMap<string, { kind: string; label: string }>

// 片段仅表示公开的显示类别，不能用于打开原会话或本机文件。
export function historyBadge(kind: string, name: string, invocation?: string) {
  const label = name.replace(/[\r\n]+/g, " ").replace(/[\\[\]]/g, "\\$&")
  const suffix = invocation ? "?invoke=" + encodeURIComponent(invocation) : ""
  return `[${label}](#share-${kind}${suffix})`
}

export function publicUserText(
  text: string,
  catalog: ShareCatalog,
  files: Map<string, string>
): string {
  const { text: body, resources } = extractUserResourcesFromText(text)
  const parts = parseUserMessageSegments(resources.length ? body : text).map(
    (part) => {
      if (part.kind === "text") return part.text
      const { refType, label, id, meta, uri } = part.attrs
      const source = meta?.composerSource
      const item =
        refType === "skill" ? catalog.get(source?.slug ?? id) : undefined
      const kind = source?.kind ?? item?.kind ?? refType
      const name = item?.label.trim() || label || id
      if (refType === "file") {
        const path = uri && meta?.fileKind !== "dir" ? fileUriToPath(uri) : null
        if (path) files.set(path, path.split(/[\\/]/).pop() || "文件")
        return historyBadge(
          meta?.fileKind === "dir" ? "folder" : "file",
          name.split(/[\\/]/).filter(Boolean).pop() || "文件"
        )
      }
      return historyBadge(
        kind,
        name,
        meta?.invocationPrefix ? meta.invocationPrefix + id : undefined
      )
    }
  )
  const row = resources.map((resource) =>
    historyBadge(
      knowledgeSourceKind(resource.uri) ? "knowledge" : "resource",
      resource.name.split(/[\\/]/).pop() || "附件"
    )
  )
  return [parts.join(""), row.join(" ")].filter(Boolean).join("\n")
}
