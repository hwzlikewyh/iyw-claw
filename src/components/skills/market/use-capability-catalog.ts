import { useEffect, useState } from "react"
import { onMarketCatalogChanged } from "@/lib/market-catalog-events"
import {
  mcpListMarketplaces,
  mcpScanLocal,
  mcpSearchMarketplace,
} from "@/lib/api"
import { getSkillMarketSource } from "@/lib/skill-market-source"
import { toErrorMessage } from "@/lib/app-error"
import type { McpMarketplaceItem } from "@/lib/types"

export type CatalogEntry =
  | {
      key: string
      kind: "skill" | "plugin"
      name: string
      source: "official" | "user" | "organization"
      item: import("@/lib/skill-market").SkillMarketV2Item
    }
  | {
      key: string
      kind: "connector"
      name: string
      source: string
      providerName: string
      installed: boolean
      item: McpMarketplaceItem
    }
const CATALOG_BATCH = 50

async function connectorEntries(
  current: () => boolean,
  publish: (items: CatalogEntry[]) => void
): Promise<void> {
  const [providers, local] = await Promise.all([
    mcpListMarketplaces(),
    mcpScanLocal(),
  ])
  if (!providers.length) throw Error("Connector catalog is unavailable")
  const installed = new Set(local.map((item) => item.id))
  for (const provider of providers) {
    let offset = 0
    const seen = new Set<string>()
    while (current()) {
      const page = await mcpSearchMarketplace({
        providerId: provider.id,
        offset,
        limit: CATALOG_BATCH,
      })
      const fresh = page.filter((item) => !seen.has(item.server_id))
      if (page.length && !fresh.length)
        throw Error("Connector catalog pagination repeated")
      const batch: CatalogEntry[] = []
      for (const item of fresh) {
        seen.add(item.server_id)
        batch.push({
          key: `connector:${provider.id}:${item.server_id}`,
          kind: "connector",
          name: item.name,
          source: `provider:${provider.id}`,
          providerName: provider.name,
          installed: installed.has(item.server_id),
          item,
        })
      }
      publish(batch)
      if (page.length < CATALOG_BATCH) break
      offset += page.length
    }
    if (!current()) break
  }
}

async function skillEntries(
  current: () => boolean,
  publish: (items: CatalogEntry[]) => void
): Promise<void> {
  const source = getSkillMarketSource()
  let cursor: string | null = null
  const seen = new Set<string>()
  while (current()) {
    const result = await source.list({
      view: "all",
      publisher: "all",
      distribution: "all",
      compatibility: "all",
      category: null,
      q: "",
      sort: "recommended",
      cursor,
      limit: CATALOG_BATCH,
    })
    publish(
      result.items.map((item) => ({
        key: `${item.packageType}:${item.id}`,
        kind: item.packageType === "plugin" ? "plugin" : "skill",
        name: item.displayName,
        source:
          item.audience === "organization" ? "organization" : item.publisher,
        item,
      }))
    )
    cursor = result.nextCursor
    if (!cursor) break
    if (seen.has(cursor)) throw Error("Skill catalog pagination repeated")
    seen.add(cursor)
  }
}

export function useCapabilityCatalog() {
  const [revision, setRevision] = useState(0)
  useEffect(
    () => onMarketCatalogChanged(() => setRevision((value) => value + 1)),
    []
  )
  const [state, setState] = useState({
    revision: -1,
    items: [] as CatalogEntry[],
    error: "",
    pending: true,
  })
  useEffect(() => {
    let active = true
    let pending = 2
    const entries = new Map<string, CatalogEntry>()
    const errors: string[] = []
    const publish = () => {
      if (!active) return
      const items = Array.from(entries.values()).sort(
        (a, b) => a.name.localeCompare(b.name) || a.key.localeCompare(b.key)
      )
      setState({
        revision,
        items,
        pending: pending > 0,
        error: errors.join(" · "),
      })
    }
    const add = (batch: CatalogEntry[]) => {
      if (!active) return
      for (const item of batch) entries.set(item.key, item)
      if (batch.length) publish()
    }
    const settle = (request: Promise<void>) => {
      void request
        .catch((cause) => errors.push(toErrorMessage(cause)))
        .finally(() => {
          pending -= 1
          publish()
        })
    }
    settle(skillEntries(() => active, add))
    settle(connectorEntries(() => active, add))
    return () => {
      active = false
    }
  }, [revision])
  const current = state.revision === revision
  return {
    items: current ? state.items : [],
    loading: !current || state.pending,
    error: current ? state.error : "",
    refresh: () => setRevision((value) => value + 1),
  }
}
