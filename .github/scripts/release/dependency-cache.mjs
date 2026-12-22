import { createHash } from "node:crypto"
import { existsSync, readFileSync } from "node:fs"
import { join } from "node:path"
import { command, output, toolchain } from "./build-inputs.mjs"
import {
  actionsApi,
  trustedPreview,
  waitForDependency,
} from "./preview-run.mjs"
import { sharedDigest } from "./component-sources.mjs"

const env = process.env
const target = env.BUILD_TARGET
const artifactLimit = 5
const digestLength = 64
const versionLine = /^(name = "iyw-claw"\nversion = )"[^"]+"$/m

function manifest(path) {
  const text = readFileSync(path, "utf8").replaceAll("\r\n", "\n")
  if (!versionLine.test(text))
    throw Error(`Missing application version in ${path}`)
  return text.replace(versionLine, '$1"<release>"')
}

function cacheName() {
  const tools = toolchain(target)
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
    ".github/scripts/release/setup-linux-native.sh",
    ".github/scripts/release/dependency-archive.sh",
  ])
    hash.update(path).update(readFileSync(path))
  if (target.startsWith("aarch64-unknown-linux"))
    hash.update(readFileSync("src-tauri/tauri.linux-arm64-ci.conf.json"))
  return `desktop-deps-v2-${target}-${hash.digest("hex")}-${env.PATH_DEPENDENCIES}`
}

async function trustedArchive(artifacts, name) {
  const candidates = artifacts.filter(
    (item) =>
      !item.expired &&
      item.name.slice(0, -digestLength) === name.slice(0, -digestLength) &&
      /^[a-f0-9]{64}$/.test(item.name.slice(-digestLength)) &&
      /^sha256:[a-f0-9]{64}$/.test(item.digest) &&
      item.workflow_run?.head_branch === "main" &&
      item.workflow_run.repository_id === item.workflow_run.head_repository_id
  )
  for (const item of candidates.slice(0, artifactLimit)) {
    const run = await actionsApi(`runs/${item.workflow_run.id}`)
    if (trustedPreview(run) && run.head_sha === item.workflow_run.head_sha)
      return item
  }
}

async function prepare() {
  const name = cacheName()
  output("name", name)
  const { artifacts } = await actionsApi(`artifacts?name=${name}&per_page=100`)
  let artifact = await trustedArchive(artifacts, name)
  if (!artifact) {
    const recent = await actionsApi("artifacts?per_page=100")
    artifact = await trustedArchive(recent.artifacts, name)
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
  const name = cacheName()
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
  ])
  const root = join("src-tauri", "target", target, "release")
  for (const directory of [".fingerprint", "build", "deps"]) {
    if (!existsSync(join(root, directory)))
      throw Error(`Incomplete compiled dependencies: ${directory}`)
  }
  output("save", "true")
}

if (process.argv[2] === "prepare") await prepare()
else if (process.argv[2] === "check-save") checkSave()
else throw Error("Expected prepare or check-save")
