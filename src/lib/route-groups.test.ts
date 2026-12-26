import { describe, expect, it } from "vitest"
import {
  effectiveMultiplier,
  formatMultiplier,
  formatMultiplierRange,
  groupCoversModel,
  groupHealth,
  groupMemberModels,
  groupMultiplierRange,
  modelHealth,
  normalizeRouteSelection,
  parseChannelOptions,
  parseRouteGroups,
  readRouteSelection,
  writeRouteSelection,
  type ChannelOptionModel,
  type RouteGroup,
} from "@/lib/route-groups"

const channelOptions: ChannelOptionModel[] = [
  {
    model: "claude-opus",
    name: "Claude Opus",
    defaultMultiplier: 0.423958,
    channels: [
      {
        id: "ch-a",
        name: "官方直连",
        provider: "Anthropic",
        status: "ok",
        latencyMs: 820,
        successRate: 99.6,
        multiplier: 0.128333,
      },
      {
        id: "ch-c",
        name: "国内节点",
        provider: "自建代理",
        status: "warn",
        latencyMs: 430,
        successRate: 99.2,
        multiplier: 0.11,
      },
      {
        id: "ch-d",
        name: "GPT 官方",
        provider: "OpenAI",
        status: "bad",
        latencyMs: null,
        successRate: 81.4,
        multiplier: 0.0925,
      },
    ],
  },
]

const group: RouteGroup = {
  id: "daily-coding",
  name: "日常编码",
  note: null,
  enabled: true,
  isDefault: true,
  routing: "fast",
  members: [
    { model: "claude-opus", channel: "ch-a" },
    { model: "claude-opus", channel: "ch-c" },
    { model: "claude-opus", channel: "ch-off", off: true },
    { model: "claude-opus", channel: "ch-invalid", invalid: true },
  ],
  ruleCount: 0,
  affinity: "session",
}

describe("parseChannelOptions", () => {
  it("unwraps the response envelope and snake_case fields", () => {
    const parsed = parseChannelOptions({
      code: 1,
      data: {
        models: [
          {
            model: "claude-opus",
            name: "Claude Opus",
            default_multiplier: 0.423958,
            channels: [
              {
                id: "ch-a",
                name: "官方直连",
                provider: "Anthropic",
                status: "ok",
                latency_ms: 820,
                success_rate: 99.6,
                multiplier: 0.128333,
              },
            ],
          },
        ],
      },
    })
    expect(parsed).toEqual([
      {
        model: "claude-opus",
        name: "Claude Opus",
        defaultMultiplier: 0.423958,
        channels: [
          {
            id: "ch-a",
            name: "官方直连",
            provider: "Anthropic",
            status: "ok",
            latencyMs: 820,
            successRate: 99.6,
            multiplier: 0.128333,
          },
        ],
      },
    ])
  })

  it("returns an empty list for malformed payloads", () => {
    expect(parseChannelOptions(null)).toEqual([])
    expect(parseChannelOptions({})).toEqual([])
    expect(parseChannelOptions({ models: [{ channels: [] }] })).toEqual([])
    expect(
      parseChannelOptions({ models: [{ model: "m", channels: [{}] }] })
    ).toEqual([
      { model: "m", name: "m", defaultMultiplier: null, channels: [] },
    ])
  })

  it("normalizes string int64 ids and unknown health status", () => {
    const parsed = parseChannelOptions({
      models: [
        {
          model: "m",
          channels: [{ id: 123, status: "mystery", latency: "slow" }],
        },
      ],
    })
    expect(parsed[0].channels[0]).toMatchObject({
      id: "123",
      name: "123",
      status: "off",
      latencyMs: null,
    })
  })
})

describe("parseRouteGroups", () => {
  it("parses a group list with snake_case fields", () => {
    const groups = parseRouteGroups({
      groups: [
        {
          id: "daily-coding",
          name: "日常编码",
          is_default: true,
          routing: "fast",
          members: [{ model: "claude-opus", channel: "ch-a" }],
          rules: [{ when: "x" }],
        },
      ],
    })
    expect(groups).toEqual([
      {
        id: "daily-coding",
        name: "日常编码",
        note: null,
        enabled: true,
        isDefault: true,
        routing: "fast",
        members: [
          {
            model: "claude-opus",
            channel: "ch-a",
            weight: undefined,
            off: false,
            invalid: false,
          },
        ],
        ruleCount: 1,
        affinity: null,
      },
    ])
  })

  it("skips entries without an id or members", () => {
    const groups = parseRouteGroups({
      groups: [{ name: "missing id" }, { id: "g1", members: [{ model: "m" }] }],
    })
    expect(groups).toHaveLength(1)
    expect(groups[0].members).toEqual([])
  })
})

describe("multiplication helpers", () => {
  it("computes the range over enabled members only", () => {
    expect(groupMultiplierRange(group, channelOptions)).toEqual({
      min: 0.11,
      max: 0.128333,
    })
  })

  it("returns null when no member channel is available", () => {
    const empty = { ...group, members: [{ model: "m", channel: "missing" }] }
    expect(groupMultiplierRange(empty, channelOptions)).toBeNull()
  })

  it("reports group health by best available status", () => {
    expect(groupHealth(group, channelOptions)).toBe("ok")
    const warnOnly: RouteGroup = {
      ...group,
      members: [{ model: "claude-opus", channel: "ch-c" }],
    }
    expect(groupHealth(warnOnly, channelOptions)).toBe("warn")
    const badOnly: RouteGroup = {
      ...group,
      members: [{ model: "claude-opus", channel: "ch-d" }],
    }
    expect(groupHealth(badOnly, channelOptions)).toBe("bad")
    expect(groupHealth({ ...group, members: [] }, channelOptions)).toBe("off")
  })

  it("formats equal and ranged multipliers with six decimals", () => {
    expect(formatMultiplier(0.128333)).toBe("0.128333x")
    expect(formatMultiplier(0.11)).toBe("0.110000x")
    expect(formatMultiplier(1)).toBe("1.000000x")
    expect(formatMultiplierRange({ min: 0.128333, max: 0.128333 })).toBe(
      "0.128333x"
    )
    expect(formatMultiplierRange({ min: 0.11, max: 0.128333 })).toBe(
      "0.110000x ~ 0.128333x"
    )
  })
})

describe("model coverage", () => {
  const multiModel: RouteGroup = {
    ...group,
    members: [
      { model: "claude-opus", channel: "ch-a" },
      { model: "claude-opus", channel: "ch-c" },
      { model: "claude-sonnet", channel: "ch-b" },
      { model: "claude-haiku", channel: "ch-e", off: true },
      { model: "gpt-5", channel: "ch-f", invalid: true },
    ],
  }

  it("lists enabled member models once, in member order", () => {
    expect(groupMemberModels(multiModel)).toEqual([
      "claude-opus",
      "claude-sonnet",
    ])
    expect(groupMemberModels({ ...group, members: [] })).toEqual([])
  })

  it("reports whether the group covers the requested model", () => {
    expect(groupCoversModel(multiModel, "claude-opus")).toBe(true)
    expect(groupCoversModel(multiModel, "claude-sonnet")).toBe(true)
    expect(groupCoversModel(multiModel, "claude-haiku")).toBe(false)
    expect(groupCoversModel(multiModel, "gpt-5")).toBe(false)
    expect(groupCoversModel(group, "claude-opus")).toBe(true)
  })

  it("reports model health by best channel status", () => {
    expect(modelHealth("claude-opus", channelOptions)).toBe("ok")
    const warnOnly: ChannelOptionModel[] = [
      {
        ...channelOptions[0],
        channels: [channelOptions[0].channels[1]],
      },
    ]
    expect(modelHealth("claude-opus", warnOnly)).toBe("warn")
    const badOnly: ChannelOptionModel[] = [
      {
        ...channelOptions[0],
        channels: [channelOptions[0].channels[2]],
      },
    ]
    expect(modelHealth("claude-opus", badOnly)).toBe("bad")
    expect(modelHealth("unknown-model", channelOptions)).toBe("off")
    expect(modelHealth("claude-opus", [])).toBe("off")
  })
})

describe("selection", () => {
  it("uses the selected channel multiplier and falls back to model default", () => {
    expect(
      effectiveMultiplier("claude-opus", channelOptions, {
        routeGroup: null,
        channel: "ch-c",
      })
    ).toBe(0.11)
    expect(
      effectiveMultiplier("claude-opus", channelOptions, {
        routeGroup: null,
        channel: "unknown",
      })
    ).toBe(0.423958)
    expect(
      effectiveMultiplier("claude-opus", channelOptions, {
        routeGroup: null,
        channel: null,
      })
    ).toBe(0.423958)
  })

  it("hides per-model multiplier while a route group is selected", () => {
    expect(
      effectiveMultiplier("claude-opus", channelOptions, {
        routeGroup: "daily-coding",
        channel: "ch-c",
      })
    ).toBeNull()
  })

  it("route group wins over channel during normalization", () => {
    expect(
      normalizeRouteSelection({ routeGroup: "g1", channel: "ch-a" })
    ).toEqual({ routeGroup: "g1", channel: null })
    expect(
      normalizeRouteSelection({ route_group: " ", channel: "ch-a" })
    ).toEqual({ routeGroup: null, channel: "ch-a" })
  })

  it("persists and restores the selection from localStorage", () => {
    expect(readRouteSelection()).toEqual({ routeGroup: null, channel: null })
    expect(writeRouteSelection({ routeGroup: null, channel: "ch-a" })).toEqual({
      routeGroup: null,
      channel: "ch-a",
    })
    expect(readRouteSelection()).toEqual({ routeGroup: null, channel: "ch-a" })
    writeRouteSelection({ routeGroup: "g1", channel: null })
    expect(readRouteSelection()).toEqual({ routeGroup: "g1", channel: null })
  })
})
