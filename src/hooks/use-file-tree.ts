"use client"

import {
  useState,
  useEffect,
  useLayoutEffect,
  useRef,
  useCallback,
} from "react"
import { createReferenceFileScan } from "@/lib/reference-file-loader"
import type { FileTreeNode } from "@/lib/types"

export interface FlatFileEntry {
  name: string
  /** Relative path from folder root (same as FileTreeNode.path) */
  relativePath: string
  kind: "file" | "dir"
  /** Pre-computed lowercase relativePath for filtering */
  lowerPath: string
  /** Pre-computed lowercase name for filtering */
  lowerName: string
}

export function flattenTree(nodes: FileTreeNode[]): FlatFileEntry[] {
  const entries: FlatFileEntry[] = []
  function walk(node: FileTreeNode) {
    entries.push({
      name: node.name,
      relativePath: node.path,
      kind: node.kind,
      lowerPath: node.path.toLowerCase(),
      lowerName: node.name.toLowerCase(),
    })
    if (node.kind === "dir" && node.children) {
      for (const child of node.children) {
        walk(child)
      }
    }
  }
  for (const node of nodes) {
    walk(node)
  }
  return entries
}

/** Check whether any ancestor directory of `path` is in `ignoredDirs`. */
export function hasIgnoredAncestor(
  path: string,
  ignoredDirs: Set<string>
): boolean {
  let idx = path.indexOf("/")
  while (idx !== -1) {
    if (ignoredDirs.has(path.slice(0, idx))) return true
    idx = path.indexOf("/", idx + 1)
  }
  return false
}

interface UseFileTreeOptions {
  folderPath: string | undefined
  enabled: boolean
  /** 文件引用菜单只在首次搜索时加载，普通文件搜索仍按 enabled 自动加载。 */
  automatic?: boolean
}

interface UseFileTreeResult {
  allFiles: FlatFileEntry[]
  loading: boolean
  loaded: boolean
  load: () => Promise<FlatFileEntry[]>
  loadRoot: () => Promise<FlatFileEntry[]>
  reset: () => void
}

interface FileLoad {
  path: string
  promise: Promise<FlatFileEntry[]>
}

interface FileScan {
  path: string
  controller: AbortController
  loader: ReturnType<typeof createReferenceFileScan>
}

const useCommitEffect =
  typeof window === "undefined" ? useEffect : useLayoutEffect

export function useFileTree({
  folderPath,
  enabled,
  automatic = true,
}: UseFileTreeOptions): UseFileTreeResult {
  const [allFiles, setAllFiles] = useState<FlatFileEntry[]>([])
  const [loading, setLoading] = useState(false)
  const [loadedPath, setLoadedPath] = useState<string | null>(null)
  const current = useRef<FileLoad | null>(null)
  const rootRequest = useRef<FileLoad | null>(null)
  const scan = useRef<FileScan | null>(null)

  const cancel = useCallback(() => {
    scan.current?.controller.abort()
    scan.current = null
    current.current = null
    rootRequest.current = null
  }, [])

  const reset = useCallback(() => {
    cancel()
    setAllFiles([])
    setLoadedPath(null)
    setLoading(false)
  }, [cancel])

  useCommitEffect(() => {
    reset()
    return cancel
  }, [folderPath, enabled, reset, cancel])

  const getScan = useCallback((path: string) => {
    if (scan.current?.path === path) return scan.current.loader
    scan.current?.controller.abort()
    const controller = new AbortController()
    const loader = createReferenceFileScan(path, controller.signal)
    scan.current = { path, controller, loader }
    return loader
  }, [])

  const load = useCallback((): Promise<FlatFileEntry[]> => {
    if (!enabled || !folderPath) return Promise.resolve([])
    if (current.current?.path === folderPath) return current.current.promise
    const request: FileLoad = {
      path: folderPath,
      promise: Promise.resolve([]),
    }
    current.current = request
    setLoading(true)
    request.promise = getScan(folderPath)
      .loadFiles()
      .then((files) => {
        if (current.current !== request) return []
        setLoadedPath(folderPath)
        setAllFiles(files)
        return files
      })
      .catch(() => {
        if (current.current === request) {
          if (scan.current?.path === folderPath) {
            scan.current.controller.abort()
            scan.current = null
          }
          current.current = null
          setLoading(false)
        }
        return []
      })
      .finally(() => {
        if (current.current === request) {
          setLoading(false)
        }
      })
    return request.promise
  }, [enabled, folderPath, getScan])

  const loadRoot = useCallback((): Promise<FlatFileEntry[]> => {
    if (!enabled || !folderPath) return Promise.resolve([])
    if (loadedPath === folderPath && current.current)
      return current.current.promise
    if (rootRequest.current?.path === folderPath)
      return rootRequest.current.promise
    const request: FileLoad = {
      path: folderPath,
      promise: Promise.resolve([]),
    }
    rootRequest.current = request
    request.promise = getScan(folderPath)
      .loadRoot()
      .then((files) => (rootRequest.current === request ? files : []))
      .catch((error) => {
        if (rootRequest.current === request) {
          rootRequest.current = null
          console.error("[reference-files] root load failed", { error })
        }
        return []
      })
    return request.promise
  }, [enabled, folderPath, getScan, loadedPath])

  useEffect(() => {
    let canceled = false
    if (automatic && enabled) {
      queueMicrotask(() => {
        if (!canceled) void load()
      })
    }
    return () => {
      canceled = true
    }
  }, [automatic, enabled, load])

  return {
    allFiles,
    loading,
    loaded: loadedPath !== null && loadedPath === folderPath,
    load,
    loadRoot,
    reset,
  }
}
