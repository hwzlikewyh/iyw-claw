"use client"

import { useCallback, useEffect, useMemo, useRef, useState } from "react"
import {
  prepareConversationFile,
  type ChatImageStorageOptions,
} from "@/lib/api"

export interface ConversationFileLink {
  path: string
  uri: string
  name: string
  mimeType: string | null
  dedupeKey: string
}

interface Options {
  contextKey?: string | null
  resourceContext?: ChatImageStorageOptions["resourceContext"]
  onReady: (
    links: ConversationFileLink[],
    options: { atCaret?: boolean }
  ) => void
  onFailure: (name: string, error: unknown) => void
}

/** 上传完成后仅向发起上传的编辑器插入引用，切换会话会使旧回调失效。 */
export function useConversationFileUpload(options: Options) {
  const { owner, generation } = useUploadOwner(options)
  const [pending, setPending] = useState<{
    owner: object | null
    count: number
  }>({
    owner: null,
    count: 0,
  })
  const { onReady, onFailure, resourceContext } = options
  const upload = useCallback(
    (links: ConversationFileLink[], insertion: { atCaret?: boolean }) => {
      const owner = generation.current
      if (!owner || links.length === 0) return
      setPending((state) => ({
        owner,
        count: state.owner === owner ? state.count + 1 : 1,
      }))
      void (async () => {
        for (const link of links) {
          if (generation.current !== owner) return
          try {
            const fileId = await prepareConversationFile(
              link.path,
              link.mimeType ?? "application/octet-stream",
              resourceContext
            )
            if (generation.current !== owner) return
            onReady(
              [{ ...link, uri: fileId ? `fusion-file:${fileId}` : link.uri }],
              insertion
            )
          } catch (error) {
            if (generation.current === owner) onFailure(link.name, error)
          }
        }
      })().finally(() => {
        setPending((state) =>
          state.owner === owner ? { owner, count: state.count - 1 } : state
        )
      })
    },
    [onReady, onFailure, resourceContext, generation]
  )
  return { pending: pending.owner === owner ? pending.count : 0, upload }
}

function useUploadOwner(options: Options) {
  const owner = useMemo(
    () => ({
      contextKey: options.contextKey,
      agentType: options.resourceContext?.agentType,
      modelId: options.resourceContext?.modelId,
    }),
    [
      options.contextKey,
      options.resourceContext?.agentType,
      options.resourceContext?.modelId,
    ]
  )
  const generation = useRef<object | null>(null)
  useEffect(() => {
    generation.current = owner
    return () => {
      generation.current = null
    }
  }, [owner])

  return { owner, generation }
}
