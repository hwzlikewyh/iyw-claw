#!/usr/bin/env node

import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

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
const required = ["node", "git", "uv"]
const allowed = new Set([
  ...required,
  "chromix",
  "agent-browser",
  "officecli",
  "agent-reach",
  "cua-driver",
  "open-computer-use",
  "environment-maintainer",
])
const endpoint = new URL(
  `${(
    process.env.IYW_CLAW_FUSION_API_BASE_URL ||
    "https://gateway.iyw.cn/iyw-fusion-api"
  ).replace(/\/$/, "")}/app-updates/v1/environment/resolve`
)
assert.equal(endpoint.protocol, "https:")
assert.ok(!endpoint.username && !endpoint.password)

function validatePlan(plan, target, arch) {
  assert.equal(plan.pcVersion, version)
  assert.equal(plan.target, target)
  assert.equal(plan.arch, arch)
  assert.ok(plan.catalogRevision > 0 && plan.bindingRevision > 0)
  assert.ok(Array.isArray(plan.actions))
  const seen = new Set()
  for (const action of plan.actions) {
    assert.ok(
      allowed.has(action.componentId),
      `unsupported environment component: ${action.componentId}`
    )
    assert.ok(!seen.has(action.componentId), "duplicate environment component")
    seen.add(action.componentId)
    assert.equal(action.action, "install")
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
  if (target !== "windows7") {
    for (const id of required)
      assert.ok(seen.has(id), `missing required component: ${id}`)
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

async function verifyPlatform(target, arch, osVersion) {
  const response = await fetch(endpoint, {
    method: "POST",
    redirect: "error",
    headers: { "content-type": "application/json" },
    signal: AbortSignal.timeout(30_000),
    body: JSON.stringify({
      schemaVersion: 1,
      installationId: "release-environment-preflight",
      clientVersion: version,
      pcVersion: version,
      channel: "stable",
      runtime: "desktop",
      target,
      arch,
      ...(osVersion ? { osVersion } : {}),
      inventory: [],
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
  if (osVersion) validateMacOS(envelope.data, osVersion)
  return validatePlan(envelope.data, target, arch)
}

for (const [target, arch] of platforms) {
  try {
    const components = await verifyPlatform(target, arch)
    if (target === "darwin") {
      await verifyPlatform(target, arch, "11.0")
      await verifyPlatform(target, arch, "13.5")
    }
    console.log(
      `[environment-plan] ${version} ${target}/${arch}: ${components}`
    )
  } catch (error) {
    const message = error instanceof Error ? error.message : "unknown failure"
    console.error(
      `[environment-plan] ${version} ${target}/${arch} failed: ${message}`
    )
    process.exitCode = 1
  }
}
