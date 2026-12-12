import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import {
  appendFileSync, chmodSync, copyFileSync, createReadStream, existsSync,
  lstatSync, mkdirSync, readFileSync, readdirSync, renameSync, statSync, writeFileSync,
} from "node:fs"
import { dirname, join } from "node:path"
import { github } from "./github-assets.mjs"
import { verifyHelperBinary } from "../../../src-tauri/scripts/xinghe-worker-binary.mjs"

const API_TIMEOUT_MS = 30_000
const MAX_SOURCE_RUNS = 5
const BUILD_ENV_PREFIXES = ["CARGO_PROFILE_RELEASE_", "IYW_CLAW_COMPUTER_"]
const BUILD_ENV_NAMES = new Set([
  "CARGO_ENCODED_RUSTFLAGS", "RUSTFLAGS", "MACOSX_DEPLOYMENT_TARGET", "TAURI_CONFIG",
  "APPLE_SIGNING_IDENTITY", "APPLE_TEAM_ID",
  "IYW_AGENT_RELEASE_PUBLIC_KEY", "IYW_TOOLCHAIN_RELEASE_PUBLIC_KEY",
])
const api = path => github(path, [], { timeout: API_TIMEOUT_MS })
const env = process.env
const target = env.BUILD_TARGET
const allowed = new Set(["x86_64-pc-windows-msvc", "x86_64-apple-darwin", "aarch64-apple-darwin"])
if (!allowed.has(target)) throw Error("Unsupported compiled desktop target")
const executable = target.includes("windows") ? "iyw-claw.exe" : "iyw-claw"
const directory = join(env.RUNNER_TEMP, `compiled-desktop-${target}`)
const identityFile = join(directory, "inputs.json")
const binary = join("src-tauri/target", target, "release", executable)
const command = (program, args) => execFileSync(program, args, { encoding: "utf8", windowsHide: true }).trim()
const output = (key, value) => appendFileSync(env.GITHUB_OUTPUT, `${key}=${value}\n`)
const source = () => command("git", ["rev-parse", "HEAD"])

async function digest(path) {
  const hash = createHash("sha256")
  for await (const bytes of createReadStream(path)) hash.update(bytes)
  return hash.digest("hex")
}

async function hashFiles(hash, path) {
  const stat = lstatSync(path)
  if (stat.isSymbolicLink()) throw Error("Compiled input must not be a symbolic link")
  if (stat.isDirectory()) {
    for (const file of readdirSync(path).sort()) await hashFiles(hash, join(path, file))
  } else {
    hash.update(path.replaceAll("\\", "/")).update("\0").update(await digest(path))
  }
}

async function identity() {
  command("git", ["diff", "--quiet", "HEAD", "--", "src-tauri/src", "harness", ".cargo",
    "src-tauri/Cargo.toml", "src-tauri/Cargo.lock", "src-tauri/build.rs", "src-tauri/build_computer.rs"])
  const hash = createHash("sha256")
  const settings = Object.fromEntries(Object.entries(env).filter(([name]) =>
    BUILD_ENV_NAMES.has(name) || BUILD_ENV_PREFIXES.some(prefix => name.startsWith(prefix)))
    .sort(([left], [right]) => left.localeCompare(right)))
  const inputs = {
    source: source(), target, rust: command("rustc", ["-vV"]),
    os: env.RUNNER_OS, arch: env.RUNNER_ARCH, image: env.ImageVersion,
    workflow: env.GITHUB_WORKFLOW_SHA || env.GITHUB_SHA,
    settings: createHash("sha256").update(JSON.stringify(settings)).digest("hex"),
    version: JSON.parse(readFileSync("package.json", "utf8")).version,
  }
  if (env.RUNNER_OS === "macOS") inputs.sdk = command("xcrun", ["--show-sdk-build-version"])
  hash.update(JSON.stringify(inputs))
  // 当前编译脚本和生成资源都参与身份，来源提交相同仍需逐项匹配。
  for (const file of [
    "out", "src-tauri/resources",
    ".github/scripts/release/compile-desktop.sh", ".github/workflows/build-cache-probe.yml",
    ".github/workflows/release-windows-staged.yml", "src-tauri/tauri.compile-only.conf.json",
  ]) if (existsSync(file)) await hashFiles(hash, file)
  inputs.digest = hash.digest("hex")
  return inputs
}

function trustedRun(run) {
  const workflows = [".github/workflows/release.yml", ".github/workflows/build-cache-probe.yml"]
  const branch = run.head_branch === env.GITHUB_REF_NAME || run.head_branch === "main"
  const sameRun = String(run.id) === env.GITHUB_RUN_ID
  return workflows.includes(run.path) && ["push", "workflow_dispatch"].includes(run.event) &&
    (branch || sameRun) && run.repository.full_name === env.GITHUB_REPOSITORY
}

async function prepare() {
  const inputs = await identity()
  mkdirSync(directory, { recursive: true })
  writeFileSync(identityFile, JSON.stringify(inputs))
  const name = `compiled-desktop-${target}-${inputs.digest}`
  output("name", name)
  output("directory", directory.replaceAll("\\", "/"))
  const catalog = api(`repos/${env.GITHUB_REPOSITORY}/actions/artifacts?name=${name}&per_page=100`)
  for (const item of catalog.artifacts.filter(a => !a.expired && a.name === name).slice(0, MAX_SOURCE_RUNS)) {
    const run = api(`repos/${env.GITHUB_REPOSITORY}/actions/runs/${item.workflow_run.id}`)
    if (!trustedRun(run)) continue
    output("artifact", item.id)
    output("run", run.id)
    return
  }
  console.log(`[compiled-desktop] no reusable executable for ${target}`)
}

async function restore() {
  const expected = JSON.parse(readFileSync(identityFile, "utf8"))
  const saved = JSON.parse(readFileSync(join(directory, "download/manifest.json"), "utf8"))
  const path = join(directory, "download", executable)
  if (saved.inputs.digest !== expected.digest || saved.inputs.source !== source() ||
      saved.inputs.target !== target || saved.size !== statSync(path).size ||
      saved.sha256 !== await digest(path)) throw Error("Compiled executable identity mismatch")
  verifyHelperBinary(readFileSync(path), target)
  mkdirSync(dirname(binary), { recursive: true })
  copyFileSync(path, binary + ".restoring")
  chmodSync(binary + ".restoring", 0o755)
  renameSync(binary + ".restoring", binary)
  output("hit", "true")
  console.log(`[compiled-desktop] reused ${target}, SHA-256 ${saved.sha256}`)
}

async function save() {
  const inputs = JSON.parse(readFileSync(identityFile, "utf8"))
  if (inputs.source !== source()) throw Error("Source changed during compilation")
  verifyHelperBinary(readFileSync(binary), target)
  const path = join(directory, "upload")
  mkdirSync(path, { recursive: true })
  copyFileSync(binary, join(path, executable))
  writeFileSync(join(path, "manifest.json"), JSON.stringify({
    inputs, size: statSync(binary).size, sha256: await digest(binary),
  }))
  output("directory", path.replaceAll("\\", "/"))
}

const actions = { prepare, restore, save }
if (!actions[process.argv[2]]) throw Error("Expected prepare, restore or save")
await actions[process.argv[2]]()
