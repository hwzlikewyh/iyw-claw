import { createHash } from "node:crypto"
import {
  chmodSync, copyFileSync, createReadStream, existsSync,
  lstatSync, mkdirSync, readFileSync, readdirSync, renameSync, statSync, writeFileSync,
} from "node:fs"
import { dirname, join } from "node:path"
import { isDeepStrictEqual } from "node:util"
import { command, output, targets, toolchain } from "./build-inputs.mjs"
import { actionsApi, waitForExecutable } from "./preview-run.mjs"
import { compatibleExecutable } from "./compatible-preview.mjs"
import { verifyHelperBinary } from "../../../src-tauri/scripts/xinghe-worker-binary.mjs"

const MAX_SOURCE_RUNS = 5
const env = process.env
const target = env.BUILD_TARGET
if (!targets.has(target)) throw Error("Unsupported compiled desktop target")
const executable = target.includes("windows") ? "iyw-claw.exe" : "iyw-claw"
const directory = join(env.RUNNER_TEMP, `compiled-desktop-${target}`)
const identityFile = join(directory, "inputs.json")
const priorFile = join(directory, "verified-preview.json")
const binary = join("src-tauri/target", target, "release", executable)
function source() {
  const tree = command("git", ["write-tree"])
  const expected = env.IYW_PREVIEW_TREE || command("git", ["rev-parse", "HEAD^{tree}"])
  if (tree !== expected) throw Error("Unexpected staged desktop sources")
  return tree
}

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

function revision(preview) {
  if (preview)
    return { source: preview.tree, trigger: preview.sha, workflow: preview.sha }
  return {
    source: source(),
    trigger: env.GITHUB_SHA,
    workflow: env.GITHUB_WORKFLOW_SHA || env.GITHUB_SHA,
  }
}

async function identity(preview) {
  command("git", ["diff", "--quiet", "--", "src-tauri/src", "harness", ".cargo",
    "src-tauri/Cargo.toml", "src-tauri/Cargo.lock", "src-tauri/build.rs", "src-tauri/build_computer.rs"])
  const hash = createHash("sha256")
  const inputs = {
    ...toolchain(target),
    ...revision(preview),
    version: JSON.parse(readFileSync("package.json", "utf8")).version,
  }
  if (!inputs.image) throw Error("Runner image identity is required")
  hash.update(JSON.stringify(inputs))
  for (const file of [
    "out", "src-tauri/resources",
    ".github/scripts/release/compile-desktop.sh", ".github/scripts/release/compile-with-check.mjs",
    ".github/workflows/build-cache-probe.yml", ".github/workflows/release-tauri.yml",
    ".github/workflows/release-windows-staged.yml", "src-tauri/tauri.compile-only.conf.json",
  ]) if (existsSync(file)) await hashFiles(hash, file)
  inputs.digest = hash.digest("hex")
  return inputs
}

function trustedRun(run) {
  if (run.repository.full_name !== env.GITHUB_REPOSITORY ||
      run.head_repository?.full_name !== env.GITHUB_REPOSITORY ||
      run.head_sha !== env.GITHUB_SHA) return false
  if (run.path === ".github/workflows/build-cache-probe.yml")
    return run.head_branch === "main" && run.event === "push"
  const branch = run.head_branch === env.GITHUB_REF_NAME || run.head_branch === "main"
  const sameRun = String(run.id) === env.GITHUB_RUN_ID
  return run.path === ".github/workflows/release.yml" &&
    ["push", "workflow_dispatch"].includes(run.event) && (branch || sameRun)
}

async function prepare() {
  const inputs = await identity()
  mkdirSync(directory, { recursive: true })
  writeFileSync(identityFile, JSON.stringify(inputs))
  const name = `compiled-desktop-${target}-${inputs.digest}`
  output("name", name)
  output("directory", directory.replaceAll("\\", "/"))
  const catalog = await actionsApi(`artifacts?name=${name}&per_page=100`)
  for (const item of catalog.artifacts.filter(a => !a.expired && a.name === name &&
    a.workflow_run && /^sha256:[a-f0-9]{64}$/.test(a.digest)).slice(0, MAX_SOURCE_RUNS)) {
    const run = await actionsApi(`runs/${item.workflow_run.id}`)
    if (!trustedRun(run)) continue
    output("artifact", item.id)
    output("run", run.id)
    return
  }
  const prior = await compatibleExecutable(inputs, identity)
  if (prior) {
    writeFileSync(priorFile, JSON.stringify(prior.inputs))
    output("artifact", prior.item.id)
    output("run", prior.item.workflow_run.id)
    console.log(
      `[compiled-desktop] verified release-only preview ${prior.item.workflow_run.id}`
    )
    return
  }
  const preview = await waitForExecutable(target, inputs.source, name)
  if (preview?.failure) {
    output("failed", preview.failure)
  } else if (preview?.artifact) {
    output("artifact", preview.artifact.id)
    output("run", preview.artifact.workflow_run.id)
  } else {
    console.log(`[compiled-desktop] no reusable executable for ${target}`)
  }
}

async function restore() {
  const current = JSON.parse(readFileSync(identityFile, "utf8"))
  if (current.source !== source()) throw Error("Release source changed")
  const expected = existsSync(priorFile)
    ? JSON.parse(readFileSync(priorFile, "utf8"))
    : current
  const saved = JSON.parse(
    readFileSync(join(directory, "download/manifest.json"), "utf8")
  )
  const path = join(directory, "download", executable)
  if (
    !isDeepStrictEqual(saved.inputs, expected) ||
    expected.version !== current.version ||
    expected.target !== target ||
    saved.size !== statSync(path).size ||
    saved.sha256 !== (await digest(path))
  )
    throw Error("Compiled executable identity mismatch")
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
