import { describe, expect, it } from "vitest"

import {
  filterRouteGroups,
  flattenModelGroups,
  type ModelOptionGroup,
} from "@/lib/model-config-groups"
import type { RouteGroup } from "@/lib/route-groups"

function modelGroup(
  key: string,
  name: string | null,
  ...values: string[]
): ModelOptionGroup {
  return {
    key,
    name,
    options: values.map((value) => ({ value, name: value })),
  }
}

function routeGroup(id: string, name: string): RouteGroup {
  return {
    id,
    name,
    note: null,
    enabled: true,
    isDefault: false,
    routing: "fast",
    members: [],
    ruleCount: 0,
    affinity: null,
  }
}

describe("model option rows", () => {
  it("puts route group rows ahead of the model rows", () => {
    const rows = flattenModelGroups(
      [modelGroup("anthropic", "Anthropic", "anthropic/opus")],
      [routeGroup("7", "主力组")]
    )

    expect(rows.map((row) => row.kind)).toEqual([
      "routeGroup",
      "header",
      "option",
    ])
    expect(rows[0]).toMatchObject({
      kind: "routeGroup",
      key: "route-group:7",
      group: { id: "7", name: "主力组" },
    })
  })

  it("separates route groups from a headerless model list", () => {
    const rows = flattenModelGroups(
      [modelGroup("__all__", null, "model-a")],
      [routeGroup("7", "主力组")]
    )

    expect(rows.map((row) => row.kind)).toEqual([
      "routeGroup",
      "divider",
      "option",
    ])
  })

  it("leaves the model-only row list untouched", () => {
    const rows = flattenModelGroups([
      modelGroup("__all__", null, "model-a", "model-b"),
    ])

    expect(rows.map((row) => row.kind)).toEqual(["option", "option"])
  })

  it("filters route groups by name and keeps an empty query unchanged", () => {
    const groups = [routeGroup("7", "主力组"), routeGroup("8", "Backup")]

    expect(filterRouteGroups(groups, "")).toBe(groups)
    expect(filterRouteGroups(groups, "  ")).toBe(groups)
    expect(filterRouteGroups(groups, "主力").map((group) => group.id)).toEqual([
      "7",
    ])
    expect(
      filterRouteGroups(groups, "BACKUP").map((group) => group.id)
    ).toEqual(["8"])
    expect(filterRouteGroups(groups, "missing")).toEqual([])
  })
})
