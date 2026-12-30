"use client"

import { useEffect, useSyncExternalStore } from "react"
import { create } from "zustand"
import {
  getTransport,
  onTransportChange,
  getActiveRemoteConnectionId,
} from "@/lib/transport"
import { onTransportReconnect, subscribe } from "@/lib/platform"

export const archivePeriods = [30, 60, 180, 0] as const
export type ArchivePeriod = (typeof archivePeriods)[number]
type Snapshot = { days: ArchivePeriod; archived: Record<number, string> }
type Request =
  | { action: "read" | "sweep" }
  | { action: "set_days"; days: ArchivePeriod }
  | { action: "archive" | "restore"; ids: number[] }
const INTERVAL = 60 * 60 * 1000
const EVENT = "conversation://archive-changed"
export const useArchive = create<Snapshot & { ready: boolean; error: boolean }>(
  () => ({ days: 30, archived: {}, ready: false, error: false })
)

// 同一窗口内串行更新，防止较慢的读取覆盖已提交的恢复操作。
let queue = Promise.resolve()
export function updateArchive(request: Request) {
  const transport = getTransport()
  const job = queue.then(async () => {
    if (transport !== getTransport()) throw new Error("Workspace changed")
    const result = await transport.call<Snapshot>("conversation_archive", {
      request,
    })
    if (transport !== getTransport()) throw new Error("Workspace changed")
    useArchive.setState({
      days: result.days,
      archived:
        JSON.stringify(useArchive.getState().archived) ===
        JSON.stringify(result.archived)
          ? useArchive.getState().archived
          : result.archived,
      ready: true,
      error: false,
    })
  })
  queue = job.catch((error: unknown) => {
    console.error(
      "[conversation-archive] request failed",
      request.action,
      error
    )
    if (transport === getTransport() && request.action === "read")
      useArchive.setState({ error: true })
  })
  return job
}

export function useConversationWorkspace() {
  return (
    useSyncExternalStore(
      onTransportChange,
      getActiveRemoteConnectionId,
      () => null
    ) ?? "local"
  )
}
let current: ReturnType<typeof getTransport> | undefined
export function useArchiveSync(automatic = true) {
  const transport = useSyncExternalStore(
    onTransportChange,
    getTransport,
    () => null
  )
  useEffect(() => {
    if (!transport) return
    if (current !== transport) {
      current = transport
      queue = Promise.resolve()
      useArchive.setState(useArchive.getInitialState())
    }
    let disposed = false
    const read = () => {
      if (!disposed) void updateArchive({ action: "read" })
    }
    const sweep = () => {
      if (!disposed) void updateArchive({ action: "sweep" }).catch(read)
    }
    const off = subscribe(EVENT, read)
    const sync = automatic ? sweep : read
    void off.then(sync, sync)
    const reconnect = onTransportReconnect(sync)
    const timer = window.setInterval(sync, INTERVAL)
    window.addEventListener("focus", read)
    return () => {
      disposed = true
      window.clearInterval(timer)
      window.removeEventListener("focus", read)
      reconnect?.()
      void off.then((fn) => fn()).catch(() => {})
    }
  }, [automatic, transport])
}
