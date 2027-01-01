#!/usr/bin/env node
//
// Prepare the bundled binaries before `tauri build` / `tauri dev`.
//
// What it does:
//   1. Resolves the target triple — `--target <triple>` arg, or
//      `TAURI_TARGET_TRIPLE` env, or the host's `rustc -vV` host triple.
//   2. Stages the install wizard that owns environment transactions
//      (`IYW_CLAW_INSTALLER_PATH` / `IYW_UNIFIED_INSTALLER`):
//      - Windows: `binaries/iyw-claw-installer-windows.exe` for the NSIS bundle.
//      - macOS / Linux: `binaries/wizard/` (the whole `.app` or the executable
//        plus `wizard.json`) so the app can prepare the environment on first run
//        without a resident wizard recorded by an installation.
// The main process exposes the built-in MCP server over Streamable HTTP. No
// first-party MCP executable is built or staged here.
//
// Skippable: set `IYW_CLAW_SKIP_SIDECAR=1` when iterating on the frontend
// and the wizard is already staged.
//
// Intentionally Node-only (no shell): runs identically on macOS, Linux,
// Windows GitHub runners.

import { execFileSync } from "node:child_process"
import {
  chmodSync,
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  readdirSync,
  rmSync,
  statSync,
  unlinkSync,
  writeFileSync,
} from "node:fs"
import { basename, dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"
import process from "node:process"

import { prepareNativeShare } from "./prepare-native-share.mjs"

const SRC_TAURI = resolve(dirname(fileURLToPath(import.meta.url)), "..")

function log(msg) {
  console.log(`[prepare-sidecars] ${msg}`)
}

function removeLegacyMcpSidecars() {
  const binariesDir = resolve(SRC_TAURI, "binaries")
  if (!existsSync(binariesDir)) return
  const legacyPattern = /^iyw-claw-mcp(?:-|\.|$)/i
  const removed = readdirSync(binariesDir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && legacyPattern.test(entry.name))
    .map((entry) => {
      unlinkSync(join(binariesDir, entry.name))
      return entry.name
    })
  if (removed.length > 0) {
    log(`removed ${removed.length} legacy MCP sidecar(s)`)
  }
}

function removeBundledBrowserSidecars() {
  const binariesDir = resolve(SRC_TAURI, "binaries")
  if (!existsSync(binariesDir)) return
  for (const entry of readdirSync(binariesDir)) {
    if (/^agent-browser(?:-|\.|$)/i.test(entry)) {
      unlinkSync(join(binariesDir, entry))
      log(`removed bundled browser sidecar ${entry}`)
    }
  }
}

// 运行环境事务已并入安装向导；旧助手不得再随包发布。
function removeRetiredEnvironmentHelper() {
  const binariesDir = resolve(SRC_TAURI, "binaries")
  if (!existsSync(binariesDir)) return
  for (const entry of readdirSync(binariesDir)) {
    if (/^iyw-environment(?:-|\.|$)/i.test(entry)) {
      unlinkSync(join(binariesDir, entry))
      log(`removed retired environment helper ${entry}`)
    }
  }
}

// 随包向导只有一个 Win32 产物，可同时服务 x64 与 Win7 目标，因此使用固定文件名。
export const WIZARD_FILE_NAME = "iyw-claw-installer-windows.exe"

export function wizardFileName(target) {
  if (!target.endsWith("-windows-msvc")) return null
  return WIZARD_FILE_NAME
}

// NSIS 在安装时运行向导完成环境初始化，并把它复制为常驻修复入口。
// Windows 目标缺少向导就无法出包，因此这里直接失败，而不是等到 NSIS 打包阶段。
function stageInstallerWizard(target) {
  const name = wizardFileName(target)
  if (!name) return null
  // 其他平台的随包向导不进入 Windows 安装包。
  rmSync(join(SRC_TAURI, "binaries", BUNDLED_WIZARD_DIRECTORY), {
    recursive: true,
    force: true,
  })
  const source =
    process.env.IYW_CLAW_INSTALLER_PATH || process.env.IYW_UNIFIED_INSTALLER
  if (!source) {
    throw new Error(
      "IYW_CLAW_INSTALLER_PATH / IYW_UNIFIED_INSTALLER is unset; " +
        "the Windows bundle requires the install wizard for environment setup"
    )
  }
  if (!existsSync(source))
    throw new Error(`install wizard is missing: ${source}`)
  const destination = join(SRC_TAURI, "binaries", name)
  copyFileSync(source, destination)
  log(`staged install wizard ${destination}`)
  return destination
}

export const BUNDLED_WIZARD_DIRECTORY = "wizard"

function bundledWizardRequired() {
  return process.env.IYW_CLAW_REQUIRE_BUNDLED_WIZARD === "1"
}

function isUnixTarget(target) {
  return target.includes("apple-darwin") || target.includes("linux")
}

// 整个应用包一起暂存：包内签名与公证状态保持不变，裸可执行文件放进资源目录后
// 不会被外层签名覆盖。
function stageMacWizard(source, directory) {
  let bundle = source
  if (!source.endsWith(".app")) {
    const contents = dirname(dirname(source))
    bundle = dirname(contents)
    if (
      basename(dirname(source)) !== "MacOS" ||
      basename(contents) !== "Contents" ||
      !bundle.endsWith(".app")
    ) {
      throw new Error(`install wizard must be an application bundle: ${source}`)
    }
  }
  if (!statSync(bundle).isDirectory()) {
    throw new Error(`install wizard bundle is missing: ${bundle}`)
  }
  const executables = readdirSync(join(bundle, "Contents/MacOS")).filter(
    (name) => statSync(join(bundle, "Contents/MacOS", name)).isFile()
  )
  if (executables.length !== 1) {
    throw new Error(
      `install wizard bundle must contain exactly one executable: ${bundle}`
    )
  }
  const destination = join(directory, basename(bundle))
  cpSync(bundle, destination, {
    recursive: true,
    verbatimSymlinks: true,
    preserveTimestamps: true,
  })
  const executable = join(destination, "Contents/MacOS", executables[0])
  chmodSync(executable, 0o755)
  return `${basename(bundle)}/Contents/MacOS/${executables[0]}`
}

function stageLinuxWizard(source, directory) {
  if (!statSync(source).isFile()) {
    throw new Error(`install wizard must be a regular file: ${source}`)
  }
  const destination = join(directory, basename(source))
  copyFileSync(source, destination)
  chmodSync(destination, 0o755)
  return basename(source)
}

// macOS 与 Linux 没有 NSIS 这样的安装期入口：DMG 拖拽安装和直接运行 AppImage
// 时没有常驻向导，只能由应用包内的向导完成首次环境准备。
function stageBundledWizard(target) {
  const directory = join(SRC_TAURI, "binaries", BUNDLED_WIZARD_DIRECTORY)
  // 其他目标或架构的暂存产物不能混进新包；没有向导时保留空目录，
  // 让 Tauri 资源配置在本地开发构建中仍然有效。
  rmSync(directory, { recursive: true, force: true })
  mkdirSync(directory, { recursive: true })
  const source =
    process.env.IYW_CLAW_INSTALLER_PATH || process.env.IYW_UNIFIED_INSTALLER
  if (!source) {
    if (bundledWizardRequired()) {
      throw new Error(
        "IYW_CLAW_INSTALLER_PATH / IYW_UNIFIED_INSTALLER is unset; " +
          "the macOS and Linux bundles require the install wizard for first-run environment setup"
      )
    }
    log(
      "install wizard is not provided; the bundle relies on the resident wizard recorded at install time"
    )
    return null
  }
  if (!existsSync(source))
    throw new Error(`install wizard is missing: ${source}`)
  const relative = target.includes("apple-darwin")
    ? stageMacWizard(source, directory)
    : stageLinuxWizard(source, directory)
  const executable = join(directory, relative)
  writeFileSync(
    join(directory, "wizard.json"),
    `${JSON.stringify({ schemaVersion: 1, executable: relative }, null, 2)}\n`
  )
  log(`staged bundled install wizard ${executable}`)
  return executable
}

function parseArgs(argv) {
  const args = { target: null }
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i]
    if (a === "--target" && argv[i + 1]) {
      args.target = argv[++i]
    } else if (a.startsWith("--target=")) {
      args.target = a.slice("--target=".length)
    }
  }
  return args
}

function resolveHostTriple() {
  try {
    const out = execFileSync("rustc", ["-vV"], { encoding: "utf8" })
    const line = out.split(/\r?\n/).find((l) => l.startsWith("host:"))
    if (!line) throw new Error("rustc -vV missing host: line")
    return line.replace(/^host:\s*/, "").trim()
  } catch (e) {
    throw new Error(`cannot determine host triple via rustc -vV: ${e.message}`)
  }
}

async function main() {
  if (process.env.IYW_CLAW_SKIP_SIDECAR === "1") {
    log("IYW_CLAW_SKIP_SIDECAR=1 — skipping sidecar preparation")
    return
  }

  removeLegacyMcpSidecars()
  removeBundledBrowserSidecars()
  removeRetiredEnvironmentHelper()

  const { target: cliTarget } = parseArgs(process.argv.slice(2))
  const configuredTarget = cliTarget || process.env.TAURI_TARGET_TRIPLE

  const hostTarget = resolveHostTriple()
  const target = configuredTarget || hostTarget
  prepareNativeShare(target)
  log(`target triple: ${target}`)
  // 随包向导来自安装器仓库的已签名发布；这里只落盘，签名复核交给打包前后校验。
  if (isUnixTarget(target)) stageBundledWizard(target)
  else stageInstallerWizard(target)
}

if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  await main()
}
