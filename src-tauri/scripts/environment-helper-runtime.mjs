import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { lstatSync, readFileSync } from "node:fs"
import { windowsRuntimeImports } from "./xinghe-worker-binary.mjs"
import { verifyMacOSDeployment } from "./macos-deployment-verification.mjs"
import {
  windowsBuildEnvironment,
  verifyWin7Imports,
  isWin7Target,
} from "./build-desktop-windows.mjs"

const STATIC_CRT_FLAGS = ["-C", "target-feature=+crt-static"]

export function environmentHelperHostTarget() {
  const output = execFileSync("rustc", ["-vV"], { encoding: "utf8" })
  const line = output.split(/\r?\n/).find((value) => value.startsWith("host:"))
  if (!line) throw new Error("rustc did not report a host target")
  return line.slice("host:".length).trim()
}

export function environmentHelperBuildOptions(
  target,
  environment = process.env
) {
  const env = windowsBuildEnvironment(target, environment)
  if (target.endsWith("-apple-darwin")) env.MACOSX_DEPLOYMENT_TARGET = "11.0"
  const args = []
  if (!target.endsWith("-windows-msvc")) return { args, env }
  const flags =
    isWin7Target(target)
      ? [...STATIC_CRT_FLAGS, "--cfg", "windows_slim_errors"]
      : STATIC_CRT_FLAGS
  // Cargo 优先采用环境变量中的 flags；仅对本次 helper 构建追加静态运行库。
  if (env.CARGO_ENCODED_RUSTFLAGS !== undefined) {
    env.CARGO_ENCODED_RUSTFLAGS = [env.CARGO_ENCODED_RUSTFLAGS, ...flags]
      .filter(Boolean)
      .join("\x1f")
  } else if (env.RUSTFLAGS !== undefined) {
    env.RUSTFLAGS = [env.RUSTFLAGS, ...flags].filter(Boolean).join(" ")
  } else {
    args.push("--config", `target.${target}.rustflags=${JSON.stringify(flags)}`)
  }
  return { args, env }
}

export function verifyEnvironmentRuntime(path, target) {
  if (target.endsWith("-windows-msvc")) {
    const bytes = readFileSync(path)
    verifyWin7Imports(bytes, target)
    const imports = windowsRuntimeImports(bytes, target)
    if (imports.length > 0) {
      throw new Error(
        `environment helper must use static MSVC runtime: ${path}; imports=${imports.join(", ")}`
      )
    }
    return
  }
  if (target.endsWith("-apple-darwin") && process.platform === "darwin") {
    verifyMacOSDeployment(path)
    const architecture = target.startsWith("aarch64-") ? "arm64" : "x86_64"
    const architectures = execFileSync("lipo", ["-archs", path], { encoding: "utf8" }).trim().split(/\s+/)
    if (!architectures.includes(architecture))
      throw new Error(`environment helper architecture mismatch: expected ${architecture}`)
    const dependencies = execFileSync("otool", ["-L", path], {
      encoding: "utf8",
    })
    const hostLibraries = dependencies
      .split(/\r?\n/)
      .slice(1)
      .filter((line) => /\/(?:opt\/homebrew|usr\/local\/opt)\//.test(line))
    if (hostLibraries.length > 0) {
      throw new Error(
        `environment helper must not link Homebrew libraries: ${path}; imports=${hostLibraries.join(" | ")}`
      )
    }
  }
}

export function helperFileName(target) {
  return `iyw-environment-${target}${target.includes("windows") ? ".exe" : ""}`
}

export function helperExecutableName(target) {
  return target.includes("windows") ? "iyw-environment.exe" : "iyw-environment"
}

export function verifyEnvironmentHelper(path, target, version) {
  const stats = lstatSync(path)
  if (!stats.isFile() || stats.size === 0)
    throw new Error(`environment helper must be a non-empty file: ${path}`)
  const digest = createHash("sha256").update(readFileSync(path)).digest("hex")
  console.log(
    `[verify-sidecar-bundle] environment helper: path=${path} version=${version} size=${stats.size} sha256=${digest}`
  )
  verifyEnvironmentRuntime(path, target)
  if (process.platform === "darwin" && process.arch === "x64" && target === "aarch64-apple-darwin") {
    // Intel 无法执行 ARM64，构建阶段已验证 Mach-O 架构与依赖；留给原生 ARM 验收运行身份。
    console.log("[verify-sidecar-bundle] ARM64 runtime execution deferred to native macOS verification")
    return
  }
  const output = execFileSync(path, ["--version"], {
    encoding: "utf8",
    windowsHide: true,
  }).trim()
  if (!/^iyw-environment \d+\.\d+\.\d+$/.test(output))
    throw new Error(`environment helper returned an invalid version: ${output}`)
  if (isWin7Target(target)) {
    const identity = JSON.parse(
      execFileSync(path, ["--identity"], {
        encoding: "utf8",
        windowsHide: true,
        timeout: 10_000,
      })
    )
    if (
      identity.target !== target ||
      identity.distributionTarget !== "windows7"
    )
      throw new Error(
        "environment helper was not compiled for the Win7 distribution"
      )
  }
}
