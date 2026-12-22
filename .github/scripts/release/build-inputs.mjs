import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { appendFileSync } from "node:fs"

const env = process.env
const prefixes = ["CARGO_PROFILE_RELEASE_", "IYW_CLAW_COMPUTER_"]
const variableNames = new Set([
  "CARGO_ENCODED_RUSTFLAGS",
  "RUSTFLAGS",
  "MACOSX_DEPLOYMENT_TARGET",
  "TAURI_CONFIG",
  "APPLE_SIGNING_IDENTITY",
  "APPLE_TEAM_ID",
  "IYW_AGENT_RELEASE_PUBLIC_KEY",
  "IYW_TOOLCHAIN_RELEASE_PUBLIC_KEY",
  "CC",
  "CXX",
  "CFLAGS",
  "CXXFLAGS",
  "SDKROOT",
  "RUSTC_WRAPPER",
  "RUSTC",
  "RUSTC_WORKSPACE_WRAPPER",
  "CARGO_BUILD_RUSTC",
  "CARGO_HOME",
  "CARGO_TARGET_DIR",
  "RUSTUP_TOOLCHAIN",
  "CARGO_INCREMENTAL",
  "VCToolsVersion",
  "WindowsSDKVersion",
  "ZSTD_SYS_USE_PKG_CONFIG",
])

export const targets = new Set([
  "x86_64-pc-windows-msvc",
  "x86_64-apple-darwin",
  "aarch64-apple-darwin",
  "x86_64-unknown-linux-gnu",
  "aarch64-unknown-linux-gnu",
])

export const command = (program, args) =>
  execFileSync(program, args, { encoding: "utf8", windowsHide: true }).trim()

export const output = (key, value) =>
  appendFileSync(env.GITHUB_OUTPUT, `${key}=${value}\n`)

export function toolchain(target) {
  if (!targets.has(target)) throw Error("Unsupported desktop target")
  const settings = Object.fromEntries(
    Object.entries(env)
      .filter(
        ([name]) =>
          variableNames.has(name) ||
          prefixes.some((prefix) => name.startsWith(prefix))
      )
      .sort(([left], [right]) => left.localeCompare(right))
  )
  const inputs = {
    target,
    rust: command("rustc", ["-vV"]),
    cargo: command("cargo", ["-V"]),
    os: env.RUNNER_OS,
    arch: env.RUNNER_ARCH,
    image: env.ImageVersion,
    settings: createHash("sha256")
      .update(JSON.stringify(settings))
      .digest("hex"),
  }
  if (env.RUNNER_OS === "macOS")
    inputs.sdk = command("xcrun", ["--show-sdk-build-version"])
  if (env.RUNNER_OS === "Linux") {
    inputs.compiler = command("gcc", ["-dumpfullversion"])
    inputs.host = command("gcc", ["-dumpmachine"])
    if (target.startsWith("aarch64"))
      inputs.linker = command("ld.lld", ["--version"])
    inputs.nativeLibraries = command("pkg-config", [
      "--modversion",
      "webkit2gtk-4.1",
      "gtk+-3.0",
      "openssl",
    ])
  }
  return inputs
}
