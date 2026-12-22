import { spawn, spawnSync } from "node:child_process"
import { once } from "node:events"
import { failedInput, readJobs, rustPassed } from "./release-jobs.mjs"

const env = process.env
const windows = process.platform === "win32"
const target = env.BUILD_TARGET || env.TAURI_TARGET_TRIPLE
const pollInterval = 45_000
const watch =
  env.GITHUB_WORKFLOW === "Release" ||
  (env.GITHUB_EVENT_NAME === "push" && env.GITHUB_REF === "refs/heads/main")

function compiler() {
  if (!windows)
    return ["bash", ".github/scripts/release/compile-desktop.sh", target]
  if (target !== "x86_64-pc-windows-msvc")
    throw new Error("Expected Windows x64")
  return [
    process.execPath,
    "node_modules/@tauri-apps/cli/tauri.js",
    "build",
    "--target",
    target,
    "--features",
    "tauri-runtime",
    "--config",
    "src-tauri/tauri.ci.conf.json",
    "--config",
    "src-tauri/tauri.compile-only.conf.json",
    "--no-bundle",
    "--no-sign",
    "--",
    "--timings",
    "--config",
    "profile.release.package.iyw-claw.opt-level=1",
    "--config",
    "profile.release.package.iyw-claw.codegen-units=16",
  ]
}

function stopBuild(child) {
  if (!child.pid || child.exitCode !== null || child.signalCode !== null) return
  if (windows) {
    const result = spawnSync(
      "taskkill.exe",
      ["/PID", String(child.pid), "/T", "/F"],
      {
        windowsHide: true,
      }
    )
    if (result.status !== 0) child.kill()
  } else {
    try {
      process.kill(-child.pid, "SIGTERM")
    } catch (error) {
      if (error.code !== "ESRCH") throw error
    }
  }
}

function previewFailure() {
  try {
    const jobs = readJobs()
    return { failure: failedInput(jobs), passed: rustPassed(jobs) }
  } catch {
    return { unavailable: true }
  }
}

async function compile() {
  const [program, ...args] = compiler()
  const child = spawn(program, args, {
    env: { ...env, GH_TOKEN: undefined },
    detached: !windows,
    windowsHide: true,
    stdio: "inherit",
  })
  let stopped = false
  let warned = false
  const stop = () => {
    if (stopped) return
    stopped = true
    stopBuild(child)
  }
  process.once("SIGTERM", stop)
  process.once("SIGINT", stop)
  const timer = setInterval(() => {
    const { failure, passed, unavailable } = previewFailure()
    if (unavailable && !warned) {
      console.warn(
        "::warning::Rust status unavailable. The release gate will verify it before packaging."
      )
      warned = true
    }
    if (failure || passed) clearInterval(timer)
    if (!failure) return
    console.error(
      `::error::${failure.name} ${failure.conclusion}: ${failure.html_url}`
    )
    stop()
  }, pollInterval)
  if (!watch) clearInterval(timer)
  try {
    const [code] = await once(child, "exit")
    process.exitCode = stopped ? 1 : (code ?? 1)
  } finally {
    clearInterval(timer)
  }
}

await compile()
