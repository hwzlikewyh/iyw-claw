// 随包 Rust 可执行文件共用的构建选项与运行时校验。
// 环境助手移除后，这里只服务电脑执行器（iyw-computer-helper）。
import { execFileSync } from "node:child_process"
import { readFileSync } from "node:fs"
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
        `bundled helper must use static MSVC runtime: ${path}; imports=${imports.join(", ")}`
      )
    }
    return
  }
  if (target.endsWith("-apple-darwin") && process.platform === "darwin") {
    verifyMacOSDeployment(path)
    const architecture = target.startsWith("aarch64-") ? "arm64" : "x86_64"
    const architectures = execFileSync("lipo", ["-archs", path], { encoding: "utf8" }).trim().split(/\s+/)
    if (!architectures.includes(architecture))
      throw new Error(`bundled helper architecture mismatch: expected ${architecture}`)
    const dependencies = execFileSync("otool", ["-L", path], {
      encoding: "utf8",
    })
    const hostLibraries = dependencies
      .split(/\r?\n/)
      .slice(1)
      .filter((line) => /\/(?:opt\/homebrew|usr\/local\/opt)\//.test(line))
    if (hostLibraries.length > 0) {
      throw new Error(
        `bundled helper must not link Homebrew libraries: ${path}; imports=${hostLibraries.join(" | ")}`
      )
    }
  }
}
