"use client"

import { getTransport } from "./transport"
import type { UserMemoryDocumentId } from "./user-memory-documents"

export interface AccountMemoryStatus {
  state: "connecting" | "ready" | "offline" | "signed_out" | "disabled"
  version: string
  locked: boolean
  lastSync: string | null
  detail: string | null
  count: number
  pending: number
  excluded: number
}

export type CloudRequest =
  | { operation: "status" | "sync" }
  | { operation: "withdraw" | "restore"; key: string; version: string }

export const accountMemory = (request: CloudRequest) =>
  getTransport().call<AccountMemoryStatus>("account_memory", { request })

export type GraphNode = {
  id: string
  document: UserMemoryDocumentId
  content: string
  relation: "derived_from" | "derived" | "source" | "topic"
  terms: string[]
  generated: boolean
  cloud: boolean
}

export type GraphResult = {
  id: string
  total: number
  nodes: GraphNode[]
  focus: import("./user-memory-entries").UserMemoryEntry
}

export const memoryGraph = (document: UserMemoryDocumentId, id: string) =>
  getTransport().call<GraphResult>("account_memory", {
    request: { operation: "graph", document, id },
  })

export type RecentMemoryTask = Pick<
  import("@/lib/types").DbConversationSummary,
  "id" | "folder_id" | "title" | "agent_type" | "status" | "updated_at"
>

export const recentMemoryTasks = () =>
  getTransport().call<RecentMemoryTask[]>("account_memory", {
    request: { operation: "recent" },
  })
