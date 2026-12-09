"use client"

import { useEffect, useState } from "react"
import {
  isRemoteImageUrl,
  readChatImagePreview,
} from "@/components/image-editor/remote-image-source"
import { isDesktop, isRemoteDesktopMode } from "@/lib/transport"

async function localImageUrl(id: number, uri: string, signal: AbortSignal) {
  const blob = await readChatImagePreview(id, uri)
  if (!blob || signal.aborted) return null
  const source = URL.createObjectURL(blob)
  const release = () => URL.revokeObjectURL(source)
  signal.addEventListener("abort", release, { once: true })
  try {
    const image = new Image()
    image.src = source
    await image.decode()
    return source
  } catch (error) {
    signal.removeEventListener("abort", release)
    release()
    throw error
  }
}

export function useChatImagePreview(
  uri: string | null | undefined,
  conversationId: number | undefined,
  enabled: boolean
) {
  const lookup = Boolean(
    enabled &&
    conversationId &&
    conversationId > 0 &&
    uri &&
    isRemoteImageUrl(uri) &&
    isDesktop() &&
    !isRemoteDesktopMode()
  )
  const [result, setResult] = useState<{
    conversationId: number
    uri: string
    source: string | null
  } | null>(null)

  useEffect(() => {
    if (!lookup || !conversationId || !uri) return
    const controller = new AbortController()
    const settle = (source: string | null) => {
      if (!controller.signal.aborted) setResult({ conversationId, uri, source })
    }
    void localImageUrl(conversationId, uri, controller.signal).then(
      settle,
      () => {
        if (!controller.signal.aborted)
          console.warn("[image-viewer] local attachment unavailable", {
            conversationId,
          })
        settle(null)
      }
    )
    return () => {
      controller.abort()
      setResult(null)
    }
  }, [conversationId, lookup, uri])

  const resolved =
    result && result.conversationId === conversationId && result.uri === uri
  return {
    src: lookup && resolved ? result.source : null,
    loading: lookup && !resolved,
  }
}
