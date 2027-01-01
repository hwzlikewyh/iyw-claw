import assert from "node:assert/strict"
import { spawnSync } from "node:child_process"
import { createHash, randomUUID } from "node:crypto"
import { copyFileSync, existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs"
import { homedir, tmpdir } from "node:os"
import { basename, dirname, join, resolve, sep } from "node:path"
import { fileURLToPath } from "node:url"
import { assertCleanInstallState, assertDisposableRunner, commandDiagnostic } from "./nsis-smoke-windows.mjs"

const srcTauri = resolve(dirname(fileURLToPath(import.meta.url)), "..")
const environment = join(homedir(), ".iyw-claw")
const installRoot = join(tmpdir(), `iyw-environment-installer-${randomUUID()}`)
const currentPath = join(environment, "inventory/environment-current.json")
const repairPath = join(environment, "maintenance/repair.json")
const reportDir = join(srcTauri, "target/environment-installer-acceptance")
const report = { checks: [], commands: [] }
const timeoutMs = 35 * 60 * 1000
const retired = ["agent-reach", "opencli", "environment-maintainer"]

function execute(file, args, env = process.env) {
  const started = Date.now()
  const result = spawnSync(file, args, {
    encoding: "utf8", windowsHide: true, timeout: timeoutMs,
    maxBuffer: 8 * 1024 * 1024, env,
  })
  report.commands.push({
    executable: basename(file),
    action: args.join(" "),
    exitCode: result.status,
    durationMs: Date.now() - started,
  })
  assert.ifError(result.error)
  return result
}

function success(file, args) {
  const result = execute(file, args)
  assert.equal(result.status, 0, commandDiagnostic(basename(file), result))
  return result.stdout
}

function digest(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex")
}

function check(name) {
  report.checks.push(name)
  console.log(`[installer-acceptance] PASS ${name}`)
}

function files(root) {
  return readdirSync(root, { recursive: true }).map((name) => join(root, name))
}

// 环境事务与后续修复都由安装时登记的常驻向导承担。
function residentWizard() {
  assert.ok(existsSync(repairPath), "Environment repair entrypoint is missing")
  const wizard = JSON.parse(readFileSync(repairPath, "utf8")).installer
  assert.ok(wizard && existsSync(wizard), `Recorded environment repair wizard is missing: ${wizard}`)
  return wizard
}

// diagnose 以退出码区分健康与缺失（10）；两种都说明向导本身可运行。
function diagnose(wizard) {
  const result = execute(wizard, ["environment", "diagnose"])
  assert.ok(
    [0, 10].includes(result.status),
    commandDiagnostic(basename(wizard), result)
  )
  const line = result.stdout
    .split(/\r?\n/)
    .filter((value) => value.trim().startsWith("{"))
    .pop()
  assert.ok(line, `diagnose produced no status line: ${result.stdout}`)
  return JSON.parse(line)
}

function verifyInstall(installer, sentinels) {
  const args = ["/S", `/D=${installRoot}`]
  success(installer, args)
  const wizard = residentWizard()
  assert.equal(diagnose(wizard).status, "healthy")
  assert.ok(!existsSync(join(installRoot, "app/iyw-environment.exe")), "Retired helper must not be installed")
  const before = JSON.parse(readFileSync(currentPath))
  const ids = before.components.map((component) => component.componentId)
  assert.ok(["node", "git", "uv"].every((id) => ids.includes(id)))
  assert.ok(!ids.some((id) => retired.includes(id)))
  check("real NSIS fresh installation prepares the managed tools through the wizard")
  const currentDigest = digest(currentPath)
  const app = join(installRoot, "app/iyw-claw.exe")
  const appDigest = digest(app)
  const failed = execute(installer, args, {
    ...process.env, IYW_CLAW_FUSION_API_BASE_URL: "https://127.0.0.1:1",
  })
  assert.notEqual(failed.status, 0, "Offline reinstall must not report success")
  assert.match(readFileSync(join(environment, "logs/environment/last-error.log"), "utf8"), /NETWORK/)
  assert.equal(digest(currentPath), currentDigest)
  assert.equal(digest(app), appDigest)
  check("failed offline reinstall preserves the previous application and environment")
  success(installer, args)
  const after = JSON.parse(readFileSync(currentPath))
  assert.deepEqual(after.components, before.components)
  for (const path of sentinels) assert.equal(readFileSync(path, "utf8"), "preserve user data\n")
  check("online reinstall reuses component paths and preserves user data")
}

function uninstall() {
  const uninstaller = files(installRoot).find((path) => /[\\/]uninstall\.exe$/i.test(path))
  assert.ok(uninstaller, "Installed uninstaller is missing")
  // _?= disables NSIS self-copying; run outside app and wait for actual completion.
  const temporaryUninstaller = join(tmpdir(), `iyw-uninstaller-${randomUUID()}.exe`)
  copyFileSync(uninstaller, temporaryUninstaller)
  try {
    success(temporaryUninstaller, ["/S", `_?=${dirname(uninstaller)}`])
  } finally {
    rmSync(temporaryUninstaller, { force: true })
  }
  assert.ok(!existsSync(join(installRoot, "app/iyw-claw.exe")), "Uninstall left the main executable")
  assertCleanInstallState()
  // 卸载保留安装根的 installer 目录；受管环境随程序数据一起删除，向导仍须可运行。
  const status = diagnose(residentWizard()).status
  console.log(`[installer-acceptance] resident wizard after uninstall reports ${status}`)
  check("resident wizard remains usable after removing the main application")
}

function verify() {
  assertDisposableRunner()
  assert.equal(process.env.RUNNER_ENVIRONMENT, "github-hosted")
  assertCleanInstallState()
  assert.ok(!existsSync(environment), "Refusing to modify an existing environment")
  const candidates = files(resolve(process.argv[2])).filter((path) => path.endsWith("-setup.exe"))
  assert.equal(candidates.length, 1, "Exactly one Windows x64 installer is required")
  const sentinels = ["config", "plugins", "browser/profiles/default"].map((folder) => {
    const directory = join(environment, folder)
    mkdirSync(directory, { recursive: true })
    const path = join(directory, "installer-preserve.txt")
    writeFileSync(path, "preserve user data\n", { flag: "wx" })
    return path
  })
  mkdirSync(installRoot)
  verifyInstall(candidates[0], sentinels)
  uninstall()
  for (const path of sentinels) assert.equal(readFileSync(path, "utf8"), "preserve user data\n")
  assert.ok(resolve(installRoot).startsWith(resolve(tmpdir()) + sep))
  if (existsSync(installRoot)) {
    assert.ok(!lstatSync(installRoot).isSymbolicLink())
    rmSync(installRoot, { recursive: true })
  }
  check("uninstall preserves config, plugins and browser profiles")
}

try {
  verify()
  report.status = "passed"
} catch (error) {
  report.status = "failed"
  report.error = error.message.replaceAll(homedir(), "<user>")
  report.logs = {}
  for (const path of [
    join(installRoot, "logs/installer.log"),
    join(installRoot, "logs/installer-initialization.log"),
    join(environment, "logs/environment/last-error.log"),
  ]) {
    if (!existsSync(path)) continue
    const tail = readFileSync(path, "utf8").slice(-4000).replaceAll(homedir(), "<user>")
    report.logs[basename(path)] = tail
    console.error(`[installer-acceptance] ${basename(path)}\n${tail}`)
  }
  throw error
} finally {
  mkdirSync(reportDir, { recursive: true })
  writeFileSync(join(reportDir, "result.json"), JSON.stringify(report, null, 2))
}
