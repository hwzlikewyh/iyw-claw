#!/usr/bin/env node

import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { validateDriver } from "./computer-driver-release.mjs"

const version =
  process.argv.slice(2).find((argument) => !argument.startsWith("--")) ||
  JSON.parse(
    readFileSync(new URL("../../package.json", import.meta.url), "utf8")
  ).version
const platforms = [
  ["windows", "x86_64"],
  ["darwin", "x86_64"],
  ["darwin", "aarch64"],
  ["linux", "x86_64"],
  ["linux", "aarch64"],
]
if (process.argv.includes("--win7")) {
  platforms.splice(
    0,
    platforms.length,
    ["windows7", "x86_64"],
    ["windows7", "i686"]
  )
}
const endpoint = new URL(
  `${(
    process.env.IYW_CLAW_FUSION_API_BASE_URL ||
    "https://gateway.iyw.cn/iyw-fusion-api"
  ).replace(/\/$/, "")}/app-updates/v1/environment/resolve`
)
assert.equal(endpoint.protocol, "https:")
assert.ok(!endpoint.username && !endpoint.password)

function validatePlan(plan, { target, arch }, inventory) {
  assert.equal(plan.pcVersion, version)
  assert.equal(plan.target, target)
  assert.equal(plan.arch, arch)
  assert.ok(plan.catalogRevision > 0 && plan.bindingRevision > 0)
  assert.ok(Array.isArray(plan.actions))
  const seen = new Set()
  for (const action of plan.actions) {
    assert.match(
      action.componentId,
      /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/,
      "invalid environment component id"
    )
    assert.ok(!seen.has(action.componentId), "duplicate environment component")
    seen.add(action.componentId)
    const installed = inventory.some(
      (item) => item.componentKey === action.componentId
    )
    assert.equal(action.action, installed ? "update" : "install")
    assert.ok(typeof action.version === "string" && action.version.length > 0)
    assert.ok(action.artifact.size > 0)
    assert.match(action.artifact.sha256, /^[a-f0-9]{64}$/)
    assert.match(action.artifact.versionId, /^[1-9][0-9]*$/)
    assert.match(action.artifact.artifactId, /^[1-9][0-9]*$/)
    const url = new URL(action.artifact.url)
    assert.equal(url.protocol, "https:")
    assert.ok(!url.username && !url.password && !url.port && !url.hash)
    assert.ok(
      url.hostname === "vol-ai.iywtu.com" ||
        (url.hostname.includes(".tos-") && url.hostname.endsWith(".volces.com"))
    )
  }
  return [...seen].join(", ")
}

function requireMinimum(current, minimum) {
  assert.match(minimum, /^\d+\.\d+(?:\.\d+)?$/)
  const actual = current.split(".").map(Number)
  const required = minimum.split(".").map(Number)
  for (let index = 0; index < 3; index += 1) {
    const difference = (actual[index] ?? 0) - (required[index] ?? 0)
    if (difference > 0) return
    assert.ok(difference >= 0, `macOS ${current} cannot run a ${minimum}+ component`)
  }
}

function validateMacOS(plan, osVersion) {
  for (const action of plan.actions) {
    requireMinimum(osVersion, action.artifact.minOsVersion || "13.5")
    if (action.componentId === "node") {
      const major = action.version.split(".")[0]
      requireMinimum(osVersion, ["20", "22"].includes(major) ? "11.0" : "13.5")
    }
  }
}

const cancellation = new AbortController()
const planTimeout = 30_000

async function resolvePlan(platform, inventory) {
  const response = await fetch(endpoint, {
    method: "POST",
    redirect: "error",
    headers: { "content-type": "application/json" },
    signal: AbortSignal.any([
      cancellation.signal,
      AbortSignal.timeout(planTimeout),
    ]),
    body: JSON.stringify({
      schemaVersion: 1,
      installationId: "release-environment-preflight",
      clientVersion: version,
      pcVersion: version,
      channel: "stable",
      runtime: "desktop",
      ...platform,
      inventory,
    }),
  })
  if (!response.ok) throw new Error(`Fusion HTTP ${response.status}`)
  const envelope = await response.json()
  if (envelope.code !== 1) {
    throw new Error(
      envelope.data?.errorCode ||
        envelope.message ||
        "Fusion environment plan unavailable"
    )
  }
  return envelope.data
}

async function verifyPlatform(target, arch, osVersion) {
  const platform = { target, arch, osVersion }
  const initial = await resolvePlan(platform, [])
  const components = validatePlan(initial, platform, [])
  if (osVersion) validateMacOS(initial, osVersion)
  if (
    target === "windows7" ||
    initial.actions.some((a) => a.componentId === "cua-driver")
  ) {
    validateDriver(initial, osVersion)
  } else {
    // 关闭自动安装时，仍须确认已装驱动能获得正确的升级计划。
    const inventory = [{ componentKey: "cua-driver" }]
    const upgrade = await resolvePlan(platform, inventory)
    validatePlan(upgrade, platform, inventory)
    if (osVersion) validateMacOS(upgrade, osVersion)
    validateDriver(upgrade, osVersion)
  }
  return components
}

async function verifyTarget([target, arch]) {
  let baseline = ""
  try {
    const components = await verifyPlatform(target, arch)
    if (target === "darwin") {
      for (baseline of ["11.0", "13.5", "14.4"]) {
        await verifyPlatform(target, arch, baseline)
      }
    }
    console.log(
      `[environment-plan] ${version} ${target}/${arch}: ${components}`
    )
  } catch (error) {
    const message = error instanceof Error ? error.message : "unknown failure"
    const system = baseline ? ` macOS ${baseline}` : ""
    throw new Error(
      `[environment-plan] ${version} ${target}/${arch}${system} failed: ${message}`
    )
  }
}

try {
  await Promise.all(platforms.map(verifyTarget))
} catch (error) {
  cancellation.abort()
  console.error(error.message)
  process.exitCode = 1
}
