"use client"

import { useCallback, useEffect, useState } from "react"
import type { Transport } from "@/lib/transport"
import { knowledgeError, type KnowledgeCategory } from "@/lib/cloud-knowledge"
import { getLibraryFolders, type LibraryFolders } from "@/lib/knowledge-library"

export function useLibraryFolders(
  transport: Transport,
  category: KnowledgeCategory
) {
  const [data, setData] = useState<LibraryFolders | null>(null)
  const [error, setError] = useState("")
  const [loadedKey, setLoadedKey] = useState("")
  const [revision, setRevision] = useState(0)
  const reload = useCallback(() => setRevision((value) => value + 1), [])
  useEffect(() => {
    let active = true
    const key = `${category}:${revision}`
    getLibraryFolders(transport, category)
      .then((next) => {
        if (!active) return
        setData(next)
        setError("")
        setLoadedKey(key)
      })
      .catch((reason) => {
        if (!active) return
        setError(knowledgeError(reason))
        setLoadedKey(key)
      })
    return () => {
      active = false
    }
  }, [transport, category, revision])
  const busy = loadedKey !== `${category}:${revision}`
  return { data, error: busy ? "" : error, busy, reload, revision }
}
