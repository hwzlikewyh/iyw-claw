import { spawnSync } from "node:child_process"
import { createHash } from "node:crypto"
import { existsSync, readFileSync } from "node:fs"
import { homedir } from "node:os"
import { join } from "node:path"
import { command, output, targets, toolchain } from "./build-inputs.mjs"
import {
  actionsApi,
  exactArchive,
  trustedArchive,
  waitForDependency,
} from "./preview-run.mjs"
import { sharedDigest } from "./component-sources.mjs"

const env = process.env
const target = env.BUILD_TARGET
const digestLength = 64
const versionLine = /^(name = "iyw-claw"\nversion = )"[^"]+"$/m

function manifest(path) {
  const text = readFileSync(path, "utf8").replaceAll("\r\n", "\n")
  if (!versionLine.test(text))
    throw Error(`Missing application version in ${path}`)
  return text.replace(versionLine, '$1"<release>"')
}

function cacheName(tools) {
  if (!tools.image || !/^[0-9a-f]{64}$/.test(env.PATH_DEPENDENCIES))
    throw Error("Missing compiler image or source digest")
  const hash = createHash("sha256")
  hash.update(JSON.stringify(tools)).update(sharedDigest(env.PATH_DEPENDENCIES))
  hash.update(manifest("src-tauri/Cargo.toml"))
  hash.update(manifest("src-tauri/Cargo.lock"))
  for (const path of [
    ".cargo/config.toml",
    "src-tauri/tauri.ci.conf.json",
    "src-tauri/tauri.compile-only.conf.json",
    ".github/scripts/release/build-inputs.mjs",
    ".github/scripts/release/component-sources.mjs",
    ".github/scripts/release/compile-desktop.sh",
    ".github/scripts/release/compile-with-check.mjs",
    ...(target.endsWith("-linux-gnu")
      ? [".github/scripts/release/setup-linux-native.sh"]
      : []),
    ".github/scripts/release/dependency-archive.sh",
  ])
    hash.update(path).update(readFileSync(path))
  if (target.startsWith("aarch64-unknown-linux"))
    hash.update(readFileSync("src-tauri/tauri.linux-arm64-ci.conf.json"))
  return `desktop-deps-v2-${target}-${hash.digest("hex")}-${env.PATH_DEPENDENCIES}`
}

async function prepare() {
  const tools = toolchain(target)
  const name = cacheName(tools)
  output("name", name)
  // 只复用 Cargo 的下载内容，和已编译的归档分别校验。应用版本不影响依赖来源。
  const sources = createHash("sha256")
    .update(tools.rust)
    .update(tools.cargo)
    .update(manifest("src-tauri/Cargo.lock"))
    .update(readFileSync(".cargo/config.toml"))
    .digest("hex")
  output("sources", `cargo-downloads-v1-${target}-${sources}`)
  output(
    "home",
    (env.CARGO_HOME || join(homedir(), ".cargo")).replaceAll("\\", "/")
  )
  let artifact = await exactArchive(name)
  if (!artifact) {
    const recent = await actionsApi("artifacts?per_page=100")
    artifact = await trustedArchive(
      recent.artifacts,
      (candidate) =>
        candidate.slice(0, -digestLength) === name.slice(0, -digestLength) &&
        /^[a-f0-9]{64}$/.test(candidate.slice(-digestLength))
    )
  }
  if (!artifact) artifact = await waitForDependency(target, name)
  if (artifact) {
    output("archive", artifact.name)
    output("artifact", artifact.id)
    output("run", artifact.workflow_run.id)
    console.log(
      `[desktop-deps] ${target} matched preview ${artifact.workflow_run.id}`
    )
  } else {
    console.log(`[desktop-deps] no matching archive for ${name}`)
  }
}

function checkSave() {
  const name = cacheName(toolchain(target))
  if (name !== env.EXPECTED_CACHE) {
    const changed = command("git", [
      "diff",
      "--name-only",
      "--ignore-cr-at-eol",
      "--",
      "src-tauri/Cargo.toml",
      "src-tauri/Cargo.lock",
    ])
    const cause = changed ? changed.split("\n").join(", ") : "build settings"
    throw Error(`Dependency cache inputs changed during compilation: ${cause}`)
  }
  command("git", [
    "diff",
    "--quiet",
    "--",
    "harness/codex",
    "src-tauri/vendor",
    "src-tauri/share-core",
    "src-tauri/db-schema",
    "src-tauri/src/db/entities",
    "src-tauri/src/db/migration",
  ])
  const root = join("src-tauri", "target", target, "release")
  for (const directory of [".fingerprint", "build", "deps"]) {
    if (!existsSync(join(root, directory)))
      throw Error(`Incomplete compiled dependencies: ${directory}`)
  }
  output("save", "true")
}

function fetchSources() {
  if (!targets.has(target)) throw Error("Unknown desktop platform")
  const timeout = 6 * 60_000
  const args = [
    "fetch",
    "--locked",
    "--manifest-path",
    "src-tauri/Cargo.toml",
    "--target",
    target,
  ]
  const result = spawnSync("cargo", args, {
    env: {
      ...env,
      GH_TOKEN: undefined,
      GITHUB_TOKEN: undefined,
      CARGO_NET_RETRY: "0",
    },
    stdio: "ignore",
    windowsHide: true,
    timeout,
  })
  if (result.status !== 0) {
    const reason = result.error?.code ?? result.signal ?? result.status
    console.warn(
      `::warning::Cargo fetch incomplete for ${target} (${reason}). Cargo will retry during compilation.`
    )
  } else console.log(`[desktop-deps] Cargo sources ready for ${target}`)
}

if (process.argv[2] === "prepare") await prepare()
else if (process.argv[2] === "fetch-sources") fetchSources()
else if (process.argv[2] === "check-save") checkSave()
else throw Error("Expected prepare, fetch-sources or check-save")
