import assert from "node:assert/strict"
import { spawnSync } from "node:child_process"
import { createHash } from "node:crypto"
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs"
import { homedir } from "node:os"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"

const srcTauri = resolve(dirname(fileURLToPath(import.meta.url)), "..")
const root = join(homedir(), ".iyw-claw")
const reportDir = join(srcTauri, "target/environment-acceptance")
const version = JSON.parse(readFileSync(join(srcTauri, "../package.json"))).version
const target = process.env.ENVIRONMENT_TARGET
const wizard =
  process.env.IYW_CLAW_INSTALLER_PATH || process.env.IYW_UNIFIED_INSTALLER
const snapshotPath = join(root, "inventory/environment-current.json")
const report = { target, version, checks: [] }
const timeoutMs = 30 * 60 * 1000
const maxOutputBytes = 16 * 1024 * 1024
const retired = ["agent-reach", "opencli", "environment-maintainer"]

// 环境事务由安装向导承担；向导是 GUI 子系统程序，进度与状态行写入继承的管道。
function run(args, expected = 0) {
  const result = spawnSync(wizard, ["environment", ...args], {
    encoding: "utf8",
    windowsHide: true,
    timeout: timeoutMs,
    maxBuffer: maxOutputBytes,
  })
  assert.ifError(result.error)
  assert.equal(result.status, expected, `${args.join(" ")}: ${result.stderr}`)
  return result.stdout
}

function diagnose(expected = 0) {
  const output = run(["diagnose"], expected)
  const line = output
    .split(/\r?\n/)
    .filter((value) => value.trim().startsWith("{"))
    .pop()
  assert.ok(line, `diagnose produced no status line: ${output}`)
  return JSON.parse(line)
}

function check(name) {
  report.checks.push(name)
  console.log(`[environment-acceptance] PASS ${name}`)
}

function digest(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex")
}

function prepare() {
  const events = run(["install", "--phase", "prepare", "--app-version", version])
  const id = readFileSync(join(root, "inventory/pending-environment.txt"), "utf8").trim()
  assert.match(id, /^[a-f0-9]{32}$/)
  return { events, id }
}

function commit(id) {
  run(["install", "--phase", "commit", "--transaction-id", id])
}

function verifyRepair(snapshot) {
  const uv = snapshot.components.find((component) => component.componentId === "uv")
  assert.ok(uv, "Acceptance version must enable uv")
  const executable = resolve(root, uv.relativePath, uv.entrypoints.uv)
  assert.ok(executable.startsWith(resolve(root, "runtime") + "/") ||
    executable.startsWith(resolve(root, "runtime") + "\\"))
  renameSync(executable, `${executable}.acceptance-damaged`)
  diagnose(10)
  const repair = run(["repair", "--app-version", version])
  assert.doesNotMatch(repair, /"phase":"downloading"/)
  assert.equal(diagnose().status, "healthy")
  const repaired = JSON.parse(readFileSync(snapshotPath))
  for (const old of snapshot.components.filter((item) => item.componentId !== "uv")) {
    assert.deepEqual(repaired.components.find((item) => item.componentId === old.componentId), old)
  }
  check("damaged uv restored from verified cache; other components unchanged")
}

function verify() {
  assert.equal(process.env.GITHUB_ACTIONS, "true")
  assert.equal(process.env.RUNNER_ENVIRONMENT, "github-hosted", "Only disposable hosted runners are allowed")
  assert.ok(target, "ENVIRONMENT_TARGET is required")
  assert.ok(wizard && existsSync(wizard), "Signed install wizard must be provided")
  assert.ok(!existsSync(root), "Refusing to modify an existing user environment")
  const sentinels = ["config", "plugins", "browser/profiles/default"].map((folder) => {
    const directory = join(root, folder)
    mkdirSync(directory, { recursive: true })
    const path = join(directory, "acceptance-preserve.txt")
    writeFileSync(path, "preserve user data\n", { flag: "wx" })
    return { path, sha256: digest(path) }
  })
  const first = prepare()
  assert.match(first.events, /"phase":"downloading"/)
  commit(first.id)
  const snapshot = JSON.parse(readFileSync(snapshotPath))
  assert.equal(snapshot.pcVersion, version)
  const ids = snapshot.components.map((component) => component.componentId)
  assert.ok(["node", "git", "uv"].every((id) => ids.includes(id)))
  assert.ok(!ids.some((id) => retired.includes(id)), "retired components must not be installed")
  assert.equal(diagnose().status, "healthy")
  check("fresh managed install and native health probes")
  const second = prepare()
  assert.doesNotMatch(second.events, /"phase":"(?:downloading|cached)"/)
  commit(second.id)
  const beforeRetry = digest(snapshotPath)
  commit(second.id)
  assert.equal(digest(snapshotPath), beforeRetry)
  check("repeat installation downloads zero bytes; commit retry is idempotent")
  verifyRepair(snapshot)
  for (const sentinel of sentinels) assert.equal(digest(sentinel.path), sentinel.sha256)
  check("config, plugins and browser profile data preserved")
}

try {
  verify()
  report.status = "passed"
} catch (error) {
  report.status = "failed"
  report.error = String(error.message).replaceAll(root, "<environment>")
  throw error
} finally {
  mkdirSync(reportDir, { recursive: true })
  writeFileSync(join(reportDir, "result.json"), JSON.stringify(report, null, 2))
}
