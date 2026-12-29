import { describe, expect, it } from "vitest"
import {
  activeGroupChannels,
  effectiveMultiplier,
  formatMultiplier,
  formatMultiplierRange,
  groupHealth,
  groupMultiplierRange,
  modelHealth,
  normalizeRouteSelection,
  parseChannelOptions,
  parseRouteGroups,
  readRouteSelection,
  routeGroupIdFromModel,
  routeGroupModelValue,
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

describe("route group model names", () => {
  it("builds and parses the model name a route group is selected as", () => {
    expect(routeGroupModelValue("7")).toBe("route-group:7")
    expect(routeGroupIdFromModel("route-group:7")).toBe("7")
    expect(routeGroupIdFromModel("  ROUTE-GROUP:12 ")).toBe("12")
    expect(routeGroupIdFromModel("claude-opus-5-6")).toBeNull()
    expect(routeGroupIdFromModel("route-group:")).toBeNull()
    expect(routeGroupIdFromModel("route-group:abc")).toBeNull()
    expect(routeGroupIdFromModel("my-route-group:7")).toBeNull()
  })
})

describe("active member channels", () => {
  it("matches channels per (model, channel) pair, not by channel id alone", () => {
    const options: ChannelOptionModel[] = [
      {
        model: "claude-opus",
        name: "Claude Opus",
        defaultMultiplier: 0.4,
        channels: [
          {
            id: "ch-a",
            name: "Opus 官方",
            provider: "Anthropic",
            status: "ok",
            latencyMs: 800,
            successRate: 99,
            multiplier: 0.2,
          },
        ],
      },
      {
        model: "claude-sonnet",
        name: "Claude Sonnet",
        defaultMultiplier: 0.1,
        channels: [
          {
            id: "ch-a",
            name: "Sonnet 官方",
            provider: "Anthropic",
            status: "warn",
            latencyMs: 400,
            successRate: 98,
            multiplier: 0.05,
          },
        ],
      },
    ]
    const mixed: RouteGroup = {
      ...group,
      members: [
        { model: "claude-opus", channel: "ch-a" },
        { model: "claude-sonnet", channel: "ch-a" },
      ],
    }
    expect(
      activeGroupChannels(mixed, options).map((item) => item.name)
    ).toEqual(["Opus 官方", "Sonnet 官方"])
  })
})

describe("model health", () => {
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
        channel: "ch-c",
      })
    ).toBe(0.11)
    expect(
      effectiveMultiplier("claude-opus", channelOptions, {
        channel: "unknown",
      })
    ).toBe(0.423958)
    expect(
      effectiveMultiplier("claude-opus", channelOptions, {
        channel: null,
      })
    ).toBe(0.423958)
  })

  it("drops a legacy persisted route group and keeps only the channel", () => {
    expect(
      normalizeRouteSelection({ routeGroup: "g1", channel: "ch-a" })
    ).toEqual({ channel: "ch-a" })
    expect(
      normalizeRouteSelection({ route_group: " ", channel: "ch-a" })
    ).toEqual({ channel: "ch-a" })
    expect(normalizeRouteSelection({ routeGroup: "g1" })).toEqual({
      channel: null,
    })
  })

  it("persists and restores the selection from localStorage", () => {
    expect(readRouteSelection()).toEqual({ channel: null })
    expect(writeRouteSelection({ channel: "ch-a" })).toEqual({
      channel: "ch-a",
    })
    expect(readRouteSelection()).toEqual({ channel: "ch-a" })
    writeRouteSelection({ channel: null })
    expect(readRouteSelection()).toEqual({ channel: null })
  })
})
