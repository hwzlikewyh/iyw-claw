"use client"

import { createContext } from "react"
import type { Node as ProseMirrorNode } from "@tiptap/pm/model"
import type { ReferenceAttrs } from "./types"
import type { SuggestionGroup, SuggestionItem } from "./suggestion/types"

export interface GroupComposerScope {
  includeStandard?: boolean
  recipientIds?: number[]
  stale?: boolean
  members: SuggestionGroup
  loadCandidates?: () => Promise<SuggestionItem[]>
  onDraftChange: (text: string) => void
}

export const GroupComposerContext = createContext<GroupComposerScope | null>(
  null
)

export function isBotReference(attrs: ReferenceAttrs) {
  return (
    attrs.refType === "agent" &&
    !attrs.uri &&
    /^(group-member-[0-9]+|group-all)$/.test(attrs.id)
  )
}

// 草稿恢复或成员发生变动后先核对引用的身份，不能把失效的 Bot 请求转交给主智能体。
export function staleBotReference(
  doc: ProseMirrorNode,
  scope: GroupComposerScope | null
) {
  if (scope?.stale) return true
  let stale = false
  doc.descendants((node) => {
    if (stale || node.type.name !== "reference") return !stale
    const attrs = node.attrs as ReferenceAttrs
    if (!isBotReference(attrs)) return false
    stale =
      !scope ||
      !scope.members.items.some(
        ({ reference }) =>
          reference.id === attrs.id && reference.label === attrs.label
      ) ||
      (!!scope.includeStandard &&
        !scope.recipientIds?.some(
          (id) => attrs.id === "group-all" || attrs.id === "group-member-" + id
        ))
    return false
  })
  return stale
}
