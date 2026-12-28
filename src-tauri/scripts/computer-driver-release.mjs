import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

// 发布检查读取主程序和环境助手编译使用的版本与归档摘要。
const source = readFileSync(
  new URL("../environment-core/src/driver_release.rs", import.meta.url),
  "utf8"
)
const version = source.match(/const DRIVER_VERSION: &str = "([^"]+)"/)?.[1]
const hashes = new Map(
  Array.from(
    source.matchAll(
      /platform:\s*"([^"]+)"[^}]*?archive_sha256:\s*"([a-f0-9]{64})"/g
    ),
    ([, platform, digest]) => [platform, digest]
  )
)

function verifyArtifact({ target, arch }, artifact) {
  const platform = [target, arch].join("-")
  const digest = hashes.get(platform)
  assert.ok(digest, "missing cua-driver release pin for " + platform)
  assert.ok(artifact, "missing cua-driver artifact for " + platform)
  assert.equal(
    artifact.sha256,
    digest,
    "cua-driver SHA-256 mismatch on " + platform
  )
  assert.equal(artifact.packageKind, target === "windows" ? "zip" : "tar_gz")
}

export function validateDriver(plan, osVersion) {
  const driver = plan.actions.find((item) => item.componentId === "cua-driver")
  const [major, minor] = (osVersion || "").split(".").map(Number)
  const legacyMac =
    plan.target === "darwin" &&
    osVersion &&
    (major < 14 || (major === 14 && minor < 4))
  if (plan.target === "windows7" || legacyMac) {
    assert.ok(!driver, "cua-driver is unsupported on this system baseline")
    return
  }
  assert.ok(version, "missing cua-driver release version")
  assert.ok(driver, "missing cua-driver " + version + " in the Fusion plan")
  assert.equal(
    driver.version,
    version,
    "cua-driver binding is " + driver.version + ", this app requires " + version
  )
  verifyArtifact(plan, driver.artifact)
}
