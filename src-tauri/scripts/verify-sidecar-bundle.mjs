#!/usr/bin/env node
// Verifies bundled sidecars from staging through disposable Windows installs.
import { execFileSync } from "node:child_process"
import {
  existsSync,
  lstatSync,
  mkdirSync,
  readdirSync,
  readFileSync,
} from "node:fs"
import { createHash } from "node:crypto"
import { basename, dirname, join, resolve } from "node:path"
import { tmpdir } from "node:os"
import { fileURLToPath } from "node:url"
import process from "node:process"
import { verifyArtifacts } from "./verify-signatures.mjs"
import { verifyWorkerBundle } from "./verify-xinghe-worker-bundle.mjs"
import { verifyInstalledNativeShare } from "./verify-native-share.mjs"
import { isWin7Target } from "./build-desktop-windows.mjs"
import {
  computerSourceFingerprint,
  verifyComputerExecutor,
} from "./computer-helper-runtime.mjs"
import { environmentHelperHostTarget } from "./environment-helper-runtime.mjs"
import {
  assertCleanInstallState,
  assertDisposableRunner,
  cleanupInstall,
  createSmokeTestId,
  installerTestArgs,
} from "./nsis-smoke-windows.mjs"

// 随包向导只有一个 Win32 产物，与目标三元组无关。
const WIZARD_FILE_NAME = "iyw-claw-installer-windows.exe"

const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url))
const SRC_TAURI = resolve(SCRIPT_DIR, "..")
const REPO_ROOT = resolve(SRC_TAURI, "..")
function log(message) {
  console.log(`[verify-sidecar-bundle] ${message}`)
}

function die(message) {
  throw new Error(message)
}

function parseArgs(argv) {
  const args = {
    installedApp: null,
    installer: null,
    target: null,
    version: null,
  }
  const keys = {
    "--installed-app": "installedApp",
    "--installer": "installer",
    "--target": "target",
    "--version": "version",
  }
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index]
    const value = argv[index + 1]
    if (Object.hasOwn(keys, arg)) {
      if (!value || value.startsWith("--")) die(`missing value for ${arg}`)
      args[keys[arg]] = value
      index += 1
    } else {
      die(`unknown argument: ${arg}`)
    }
  }
  return args
}

function readVersion(args) {
  if (args.version) return args.version
  return JSON.parse(readFileSync(join(REPO_ROOT, "package.json"), "utf8"))
    .version
}

function requireNonEmptyFile(path, label) {
  if (!existsSync(path)) die(`${label} is missing: ${path}`)
  const stats = lstatSync(path)
  if (!stats.isFile() || stats.size === 0) {
    die(`${label} must be a non-empty regular file: ${path}`)
  }
  return stats
}

function sha256(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex")
}

function logFile(label, path, version) {
  const stats = requireNonEmptyFile(path, label)
  log(
    `${label}: path=${path} version=${version} size=${stats.size} sha256=${sha256(path)}`
  )
  return stats
}

function verifyConfiguredExternalBins() {
  const config = JSON.parse(
    readFileSync(join(SRC_TAURI, "tauri.conf.json"), "utf8")
  )
  const bins = config.bundle?.externalBin ?? []
  if (bins.length > 0) {
    die(
      `Tauri externalBin must stay empty; environment transactions moved into the install wizard: ${bins.join(", ")}`
    )
  }
}

function rejectLegacyMcpSidecars(directory) {
  if (!existsSync(directory)) return
  const legacy = readdirSync(directory).filter((name) =>
    /^iyw-claw-mcp(?:-|\.|$)/i.test(name)
  )
  if (legacy.length > 0) {
    die(
      `legacy MCP sidecars must be removed before bundling: ${legacy.join(", ")}`
    )
  }
}

function rejectRetiredEnvironmentHelper(directory) {
  if (!existsSync(directory)) return
  const retired = readdirSync(directory, { recursive: true }).filter((name) =>
    /^iyw-environment(?:-|\.|$)/i.test(basename(name))
  )
  if (retired.length > 0) {
    die(
      `retired environment helper must be removed before bundling: ${retired.join(", ")}`
    )
  }
}

function isUnixTarget(target) {
  return target.includes("apple-darwin") || target.includes("linux")
}

// 发布流水线通过 IYW_CLAW_REQUIRE_BUNDLED_WIZARD=1 要求随包向导必须存在；
// 本地开发与只编译的缓存预热允许缺失。
function verifyBundledWizard(directory, version) {
  const manifest = join(directory, "wizard.json")
  if (!existsSync(manifest)) {
    if (process.env.IYW_CLAW_REQUIRE_BUNDLED_WIZARD === "1") {
      die(`bundled install wizard is missing: ${manifest}`)
    }
    log(`bundled install wizard is not staged in ${directory}`)
    return
  }
  const parsed = JSON.parse(readFileSync(manifest, "utf8"))
  if (parsed.schemaVersion !== 1 || typeof parsed.executable !== "string") {
    die(`bundled install wizard manifest is invalid: ${manifest}`)
  }
  rejectRetiredEnvironmentHelper(directory)
  const executable = join(directory, ...parsed.executable.split("/"))
  const stats = logFile("bundled install wizard", executable, version)
  if (process.platform !== "win32" && (stats.mode & 0o111) === 0) {
    die(`bundled install wizard is not executable: ${executable}`)
  }
}

function verifyStagedSidecars(target, version) {
  verifyConfiguredExternalBins()
  rejectLegacyMcpSidecars(join(SRC_TAURI, "binaries"))
  rejectRetiredEnvironmentHelper(join(SRC_TAURI, "binaries"))
  const wizard = join(SRC_TAURI, "binaries", WIZARD_FILE_NAME)
  if (existsSync(wizard)) logFile("install wizard", wizard, version)
  if (isUnixTarget(target)) {
    verifyBundledWizard(join(SRC_TAURI, "binaries", "wizard"), version)
  }
  const application = join(
    SRC_TAURI,
    "target",
    target,
    "release",
    target.includes("windows") ? "iyw-claw.exe" : "iyw-claw"
  )
  if (existsSync(application)) {
    verifyComputerExecutor(application, {
      target,
      version,
      source: computerSourceFingerprint(SRC_TAURI),
    })
  }
  if (
    target.endsWith("-windows-msvc") &&
    existsSync(wizard) &&
    (process.env.IYW_CLAW_SIGN_MODE ?? "none") !== "none"
  ) {
    verifyArtifacts([wizard])
  }
}

function resolveInstallerPath(args, target, version) {
  if (args.installer) return resolve(args.installer)
  const architecture = target.startsWith("i686") ? "x86" : "x64"
  const directories = [
    join(SRC_TAURI, "target", target, "release", "bundle", "nsis"),
    ...(isWin7Target(target)
      ? []
      : [join(SRC_TAURI, "target", "release", "bundle", "nsis")]),
  ]
  for (const directory of directories) {
    if (!existsSync(directory)) continue
    const match = readdirSync(directory)
      .filter(
        (file) =>
          file.endsWith("-setup.exe") &&
          file.includes(`_${version}_${architecture}-setup.exe`)
      )
      .sort((left, right) => left.length - right.length)[0]
    if (match) return join(directory, match)
  }
  die(`NSIS installer for v${version} (${target}) was not produced`)
}

function resolveInstalledApp(directory) {
  const appDirectory = join(directory, "app")
  if (existsSync(appDirectory)) return appDirectory
  if (existsSync(join(directory, "iyw-claw.exe"))) return directory
  if (directory.endsWith(".app")) return join(directory, "Contents", "MacOS")
  const app = readdirSync(directory)
    .filter((entry) => entry.endsWith(".app"))
    .map((entry) => join(directory, entry, "Contents", "MacOS"))
    .find((entry) => existsSync(entry))
  if (app) return app
  die(`installed application directory is missing: ${directory}`)
}

function verifyInstalledSidecars(appDirectory, target, version) {
  verifyInstalledNativeShare({ appDirectory, target, version })
  const resourceRoot = target.includes("apple-darwin")
    ? join(appDirectory, "../Resources")
    : appDirectory
  verifyWorkerBundle(resourceRoot, target)
  if (isUnixTarget(target)) {
    verifyBundledWizard(join(resourceRoot, "wizard"), version)
  }
  if ((process.env.IYW_CLAW_SIGN_MODE ?? "none") !== "none") {
    verifyArtifacts([
      join(
        appDirectory,
        process.platform === "win32" ? "iyw-claw.exe" : "iyw-claw"
      ),
    ])
  }
  rejectRetiredEnvironmentHelper(appDirectory)
  const application = join(
    appDirectory,
    target.includes("windows") ? "iyw-claw.exe" : "iyw-claw"
  )
  verifyComputerExecutor(application, {
    target,
    version,
    source: computerSourceFingerprint(SRC_TAURI),
  })
  if (!target.endsWith("-windows-msvc")) return
  // 常驻向导位于安装根的 installer 目录，环境修复入口指向它。
  const wizard = join(appDirectory, "..", "installer", "iyw-claw-installer.exe")
  if (!existsSync(wizard)) return
  logFile("resident install wizard", wizard, version)
  if ((process.env.IYW_CLAW_SIGN_MODE ?? "none") !== "none") {
    verifyArtifacts([wizard])
  }
}

function logInstallRoot(root) {
  try {
    const installerLog = join(root, "logs", "installer.log")
    if (existsSync(installerLog)) {
      log(
        `NSIS installer log: ${readFileSync(installerLog, "utf8").slice(-4000)}`
      )
    }
    const entries = readdirSync(root, { recursive: true })
    if (entries.length === 0) {
      log("NSIS temporary root is empty after installer failure")
      return
    }
    log("NSIS temporary root contents after installer failure:")
    for (const entry of entries.slice(0, 200)) {
      const path = join(root, entry)
      let size = "unknown"
      try {
        size = String(lstatSync(path).size)
      } catch {
        // The installer may remove a file while the diagnostic snapshot runs.
      }
      log(`  ${entry} (${size} bytes)`)
    }
    if (entries.length > 200) log(`  ... ${entries.length - 200} more entries`)
  } catch (error) {
    log(`could not inspect NSIS temporary root: ${error.message}`)
  }
}

function finishNsisCleanup(cleanup, failure) {
  let warnings = []
  try {
    warnings = cleanupInstall(cleanup)
  } catch (error) {
    warnings.push(error.message)
  }
  if (warnings.length > 0) {
    const message = `NSIS smoke cleanup failed: ${warnings.join("; ")}`
    if (failure)
      throw new Error(`${failure.message}; ${message}`, { cause: failure })
    die(message)
  }
  log(`removed temporary NSIS installation root: ${cleanup.smokeRoot}`)
  if (failure) throw failure
}

function verifyNsisInstaller(installer, target, version) {
  if (process.platform !== "win32") die("NSIS verification requires Windows")
  assertDisposableRunner()
  assertCleanInstallState()
  logFile("NSIS installer", installer, version)
  const testId = createSmokeTestId()
  const installRoot = join(tmpdir(), `iyw-claw-nsis-smoke-${testId}`)
  mkdirSync(installRoot)
  const cleanup = { smokeRoot: installRoot, installRoot, testId }
  let failure
  try {
    log(`installing NSIS bundle into temporary root: ${installRoot}`)
    try {
      execFileSync(
        installer,
        ["/S", ...installerTestArgs(testId), `/D=${installRoot}`],
        {
          encoding: "utf8",
          stdio: ["ignore", "pipe", "pipe"],
        }
      )
    } catch (error) {
      log(`NSIS installer exit status: ${error.status ?? "unknown"}`)
      if (error.stdout) log(`NSIS stdout: ${String(error.stdout).trim()}`)
      if (error.stderr) log(`NSIS stderr: ${String(error.stderr).trim()}`)
      logInstallRoot(installRoot)
      throw error
    }
    verifyInstalledSidecars(resolveInstalledApp(installRoot), target, version)
  } catch (error) {
    failure = error
  }
  finishNsisCleanup(cleanup, failure)
}

function main() {
  const args = parseArgs(process.argv.slice(2))
  const target =
    args.target ||
    process.env.TAURI_TARGET_TRIPLE ||
    environmentHelperHostTarget()
  const version = readVersion(args)
  const verifyNsis = Boolean(
    args.installer || process.env.IYW_CLAW_VERIFY_NSIS === "1"
  )
  if (verifyNsis) assertDisposableRunner()
  if (args.installedApp) {
    if (verifyNsis) {
      die("--installed-app cannot be combined with NSIS verification")
    }
    verifyInstalledSidecars(
      resolveInstalledApp(resolve(args.installedApp)),
      target,
      version
    )
    return
  }
  verifyStagedSidecars(target, version)
  if (verifyNsis) {
    verifyNsisInstaller(
      resolveInstallerPath(args, target, version),
      target,
      version
    )
  }
}

if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  try {
    main()
  } catch (error) {
    console.error(`[verify-sidecar-bundle][ERROR] ${error.message}`)
    process.exit(1)
  }
}
