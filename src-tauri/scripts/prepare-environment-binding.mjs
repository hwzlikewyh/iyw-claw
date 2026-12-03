#!/usr/bin/env node

import assert from "node:assert/strict"
import process from "node:process"

const version = process.argv[2]
if (!version) throw new Error("release version is required")
const adminToken =
  process.env.IYW_FUSION_ADMIN_TOKEN || process.env.FUSION_ADMIN_TOKEN
if (!adminToken) throw new Error("Fusion admin token is required")
const accessToken =
  process.env.IYW_FUSION_GATEWAY_TOKEN || process.env.FUSION_ACCESS_TOKEN
if (!accessToken) throw new Error("Fusion access token is required")

const baseUrl = (
  process.env.IYW_CLAW_FUSION_API_BASE_URL ||
  process.env.FUSION_BASE_URL ||
  "https://gateway.iyw.cn/iyw-fusion-api"
).replace(/\/$/, "")
const endpoint = new URL(
  `${baseUrl}/admin/api/agent-environment-bindings/prepare`
)
assert.equal(endpoint.protocol, "https:")
assert.ok(!endpoint.username && !endpoint.password)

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
const targets = platforms.map(([target, arch]) => ({ target, arch }))

if (targets.some(({ target }) => target === "darwin")) {
  // 先只读探测，避免旧服务创建无法追加兼容版本的不可变绑定。
  const probe = await fetch(`${baseUrl}/app-updates/v1/environment/resolve`, {
    method: "POST",
    redirect: "error",
    headers: { "content-type": "application/json" },
    signal: AbortSignal.timeout(30_000),
    body: JSON.stringify({
      schemaVersion: 1,
      installationId: "release-binding-capability-check",
      clientVersion: version,
      pcVersion: version,
      channel: "stable",
      runtime: "desktop",
      target: "darwin",
      arch: "x86_64",
      osVersion: "11.0",
      inventory: [],
    }),
  })
  await probe.body?.cancel()
  assert.equal(
    probe.headers.get("X-IYW-System-Compatibility"),
    "1",
    "Deploy Fusion system compatibility support before preparing macOS bindings"
  )
}

const response = await fetch(endpoint, {
  method: "POST",
  redirect: "error",
  headers: {
    "content-type": "application/json",
    "admin-token": adminToken,
    token: accessToken,
    "X-IYW-Admin-Actor": "github-actions-environment-binding",
  },
  signal: AbortSignal.timeout(30_000),
  body: JSON.stringify({
    pcVersion: version,
    channel: "stable",
    targets,
    ...(targets.some(({ target }) => target === "darwin")
      ? { macOsMinimumVersion: "11.0" }
      : {}),
  }),
})
if (!response.ok) throw new Error(`Fusion HTTP ${response.status}`)
const envelope = await response.json()
if (envelope.code !== 1) {
  const detail = envelope.data?.error
  if (detail?.code === "AGENT_DISTRIBUTION_INCOMPLETE" && detail.message) {
    throw new Error(`${detail.code}: ${detail.message}`)
  }
  throw new Error(
    envelope.data?.error?.code ||
      envelope.data?.errorCode ||
      envelope.message ||
      "Fusion environment binding preparation failed"
  )
}
const result = envelope.data
assert.equal(result.pcVersion, version)
assert.equal(result.channel, "stable")
assert.ok(
  Number.isInteger(result.catalogRevision) && result.catalogRevision > 0
)
assert.ok(
  Array.isArray(result.bindings) && result.bindings.length === targets.length
)
const pendingTargets = new Set(
  platforms.map(([target, arch]) => target + "/" + arch)
)
for (const binding of result.bindings) {
  assert.ok(
    pendingTargets.delete(binding.target + "/" + binding.arch),
    "unexpected or duplicate binding target"
  )
  assert.ok(binding.status === "created" || binding.status === "reused")
  assert.ok(
    Number.isInteger(binding.componentCount) &&
      binding.componentCount >= 0
  )
  console.log(
    `[environment-binding] ${version} ${binding.target}/${binding.arch}: ${binding.status} (${binding.componentCount} components)`
  )
}
console.log(`[environment-binding] catalog revision ${result.catalogRevision}`)
