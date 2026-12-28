import type {
  SessionConfigOptionInfo,
  SessionConfigSelectOptionInfo,
} from "@/lib/types"
import { isContextBudgetConfigId } from "@/lib/model-context-window"
import { isModelConfigOption } from "@/lib/model-display-name"
import type { RouteGroup } from "@/lib/route-groups"

export {
  currentModelName,
  isModelConfigOption,
  modelDisplayName,
} from "@/lib/model-display-name"

// 未分组区段使用空标题，仍保留每个模型的名称与选择值。
export interface ModelOptionGroup {
  key: string
  name: string | null
  options: SessionConfigSelectOptionInfo[]
}

// Only the model picker groups by `/` prefix — never the mode picker or any
// other agent config option. The backend ships the model option with
// `id === "model"` and no category; Codex's approval-preset option uses
// `category === "mode"`. Match on either signal so a future relabel stays safe.
function normalizedConfigId(option: SessionConfigOptionInfo): string {
  return option.id.trim().toLowerCase().replace(/_/g, "-")
}

export function isReasoningConfigOption(
  option: SessionConfigOptionInfo
): boolean {
  const id = normalizedConfigId(option)
  return (
    option.category === "thought_level" ||
    id.includes("reasoning") ||
    id.includes("thought") ||
    id.includes("effort")
  )
}

export function isFastConfigOption(option: SessionConfigOptionInfo): boolean {
  const id = normalizedConfigId(option)
  return id === "fast" || id === "fast-mode"
}

export function isModelBehaviorConfigOption(
  option: SessionConfigOptionInfo
): boolean {
  return (
    isReasoningConfigOption(option) ||
    isFastConfigOption(option) ||
    isContextBudgetConfigId(option.id)
  )
}

// The namespace before the FIRST "/", or `null` when there is no usable prefix
// (no slash, a leading slash, or a trailing slash with an empty suffix). Values
// like `openrouter/anthropic/claude` group under their first segment.
function prefixOf(value: string): string | null {
  const idx = value.indexOf("/")
  if (idx <= 0) return null
  if (idx >= value.length - 1) return null
  return value.slice(0, idx)
}

// Split a display name on its first "/", trimming both sides. Returns null when
// there's no clean split (no slash, or an empty head/tail).
function splitNamePrefix(name: string): { head: string; tail: string } | null {
  const idx = name.indexOf("/")
  if (idx < 0) return null
  const head = name.slice(0, idx).trim()
  const tail = name.slice(idx + 1).trim()
  if (!head || !tail) return null
  return { head, tail }
}

// The leading display-name segment shared by EVERY option in a group (e.g.
// "OpenCode Zen" for names like "OpenCode Zen/Big Pickle"), or null when they
// don't all repeat the same one. This is what's redundant to show on every row.
function sharedNamePrefix(
  items: SessionConfigSelectOptionInfo[]
): string | null {
  let shared: string | null = null
  for (const item of items) {
    const split = splitNamePrefix(item.name)
    if (!split) return null
    if (shared === null) shared = split.head
    else if (shared !== split.head) return null
  }
  return shared
}

// The shared display-name prefix worth stripping from a group's rows, or null to
// leave the rows untouched. A group of 2+ rows that all repeat the same leading
// segment is clearly redundant. A single-row group is only stripped when its
// name's leading segment IS the value-id prefix (a genuine `provider/model` like
// `anthropic/claude-opus`) — a lone slashed display name like `GPT-4o/preview`
// must not be mistaken for a provider prefix.
function strippablePrefix(
  valuePrefix: string,
  items: SessionConfigSelectOptionInfo[]
): string | null {
  const shared = sharedNamePrefix(items)
  if (shared === null) return null
  if (items.length < 2 && shared !== valuePrefix) return null
  return shared
}

// Build one group: when its rows share a strippable prefix, that prefix becomes
// the header and is removed from every row; otherwise the header is the value-id
// prefix and the labels are left as-is.
function buildGroup(
  valuePrefix: string,
  items: SessionConfigSelectOptionInfo[]
): ModelOptionGroup {
  const shared = strippablePrefix(valuePrefix, items)
  if (shared === null) {
    return { key: valuePrefix, name: valuePrefix, options: items }
  }
  return {
    key: valuePrefix,
    name: shared,
    options: items.map((opt) => ({
      ...opt,
      name: splitNamePrefix(opt.name)!.tail,
    })),
  }
}

function catalogDisplayGroups(
  options: SessionConfigSelectOptionInfo[]
): ModelOptionGroup[] {
  const groups = new Map<string, ModelOptionGroup>()
  const ungrouped: ModelOptionGroup = {
    key: "__all__",
    name: null,
    options: [],
  }
  for (const option of options) {
    const name = option.displayGroup
    if (!name) {
      ungrouped.options.push(option)
      continue
    }
    let group = groups.get(name)
    if (!group) {
      group = { key: `catalog:${name}`, name, options: [] }
      groups.set(name, group)
    }
    group.options.push(option)
  }
  const result = Array.from(groups.values())
  if (ungrouped.options.length) result.push(ungrouped)
  return result
}

// 显式目录分组优先。旧目录继续按模型 ID 的 provider/ 前缀归组。
export function deriveModelGroups(
  option: SessionConfigOptionInfo
): ModelOptionGroup[] | null {
  if (!isModelConfigOption(option)) return null
  if (option.kind.type !== "select") return null
  const kind = option.kind
  if (kind.groups.length > 0) return null
  if (kind.options.some((item) => item.displayGroup !== undefined)) {
    return catalogDisplayGroups(kind.options)
  }

  const prefixes = kind.options.map((opt) => prefixOf(opt.value))
  if (!prefixes.some((prefix) => prefix !== null)) return null

  const floating: SessionConfigSelectOptionInfo[] = []
  const order: string[] = []
  const byPrefix = new Map<string, SessionConfigSelectOptionInfo[]>()

  kind.options.forEach((opt, index) => {
    const prefix = prefixes[index]
    if (prefix === null) {
      floating.push(opt)
      return
    }
    let bucket = byPrefix.get(prefix)
    if (!bucket) {
      bucket = []
      byPrefix.set(prefix, bucket)
      order.push(prefix)
    }
    bucket.push(opt)
  })

  // A single provider with nothing floating beside it is only worth surfacing
  // when its rows share a redundant display prefix to strip (e.g. every row is
  // "OpenCode Zen/…"); a lone header over an already-clean list is just noise,
  // so fall back to the flat list.
  if (order.length === 1 && floating.length === 0) {
    const prefix = order[0]
    const items = byPrefix.get(prefix)!
    if (strippablePrefix(prefix, items) === null) return null
    return [buildGroup(prefix, items)]
  }

  const groups: ModelOptionGroup[] = []
  if (floating.length > 0) {
    groups.push({ key: "__ungrouped__", name: null, options: floating })
  }
  for (const prefix of order) {
    groups.push(buildGroup(prefix, byPrefix.get(prefix)!))
  }
  return groups
}

// Above this many model options the picker switches to the searchable +
// virtualized list (a Radix menu / plain list of hundreds of rows is what janks
// scrolling). Short lists (Claude's handful) keep the lightweight rendering.
export const MODEL_LIST_VIRTUALIZE_THRESHOLD = 24

// 宽窗与窄窗共用目录分组、代理分组及平铺列表。
export function modelListGroups(
  option: SessionConfigOptionInfo
): ModelOptionGroup[] {
  if (option.kind.type !== "select") return []
  const kind = option.kind
  const derived = deriveModelGroups(option)
  if (derived) return derived
  if (kind.groups.length > 0) {
    return kind.groups.map((group) => ({
      key: group.group,
      name: group.name,
      options: group.options,
    }))
  }
  return [{ key: "__all__", name: null, options: kind.options }]
}

// Filter a group list by a search query, matching each option's display name OR
// its value id (case-insensitive substring). Groups left with no matching option
// are dropped. An empty/whitespace query returns the groups unchanged.
export function filterModelGroups(
  groups: ModelOptionGroup[],
  query: string
): ModelOptionGroup[] {
  const q = query.trim().toLowerCase()
  if (!q) return groups
  const result: ModelOptionGroup[] = []
  for (const group of groups) {
    const options = group.options.filter(
      (opt) =>
        opt.name.toLowerCase().includes(q) ||
        opt.value.toLowerCase().includes(q)
    )
    if (options.length > 0) result.push({ ...group, options })
  }
  return result
}

// 路由组与模型共用同一个列表：按名称匹配，空查询原样返回。
export function filterRouteGroups(
  groups: RouteGroup[],
  query: string
): RouteGroup[] {
  const q = query.trim().toLowerCase()
  if (!q) return groups
  return groups.filter((group) => group.name.toLowerCase().includes(q))
}

// A single rendered row in the flattened model list: a route group, a group
// header (non-null group name) or a selectable model option. Route groups and
// options carry their full payload; keys are namespaced so they never collide.
export type ModelOptionRow =
  | { kind: "divider"; key: string }
  | { kind: "header"; key: string; name: string }
  | {
      kind: "option"
      key: string
      groupKey: string
      option: SessionConfigSelectOptionInfo
    }
  | { kind: "routeGroup"; key: string; group: RouteGroup }

// Flatten route groups and model groups into a single row list for a
// (virtualized) list view: route group rows first, then a header row per named
// group (headerless/floating buckets contribute no header row), followed by one
// option row per option. Stable keys are namespaced by group so the same value
// under two groups never collides.
export function flattenModelGroups(
  groups: ModelOptionGroup[],
  routeGroups: RouteGroup[] = []
): ModelOptionRow[] {
  const rows: ModelOptionRow[] = []
  for (const group of routeGroups) {
    rows.push({ kind: "routeGroup", key: `route-group:${group.id}`, group })
  }
  for (const group of groups) {
    if (group.name !== null) {
      rows.push({
        kind: "header",
        key: `header:${group.key}`,
        name: group.name,
      })
    } else if (rows.length > 0) {
      rows.push({ kind: "divider", key: `divider:${group.key}` })
    }
    for (const option of group.options) {
      rows.push({
        kind: "option",
        key: `option:${group.key}:${option.value}`,
        groupKey: group.key,
        option,
      })
    }
  }
  return rows
}
