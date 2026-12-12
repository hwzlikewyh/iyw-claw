"use client"

import { useCallback } from "react"

export interface ConversationFileLink {
  path: string
  uri: string
  name: string
  mimeType: string | null
  dedupeKey: string
}

interface Options {
  onReady: (
    links: ConversationFileLink[],
    options: { atCaret?: boolean }
  ) => void
}

/** 普通文件使用已暂存的本地路径，交给智能体的文件工具读取。 */
export function useConversationFileUpload(options: Options) {
  const { onReady } = options
  const upload = useCallback(
    (links: ConversationFileLink[], insertion: { atCaret?: boolean }) => {
      if (links.length > 0) onReady(links, insertion)
    },
    [onReady]
  )
  return { pending: 0, upload }
}
