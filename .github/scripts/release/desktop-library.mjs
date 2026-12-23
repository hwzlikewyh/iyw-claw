import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import {
  closeSync,
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readFileSync,
  readdirSync,
  renameSync,
  utimesSync,
  writeFileSync,
} from "node:fs"
import { dirname, join } from "node:path"
import { command, output, targets } from "./build-inputs.mjs"
import { sha256 } from "./github-assets.mjs"
import { exactArchive } from "./preview-run.mjs"

const env = process.env
const target = env.BUILD_TARGET
const root = "src-tauri/target"
const cache = join(env.RUNNER_TEMP, "desktop-library")
const identity = join(env.RUNNER_TEMP, "desktop-library.json")
const archive = join(cache, "library.tar")
const receipt = join(cache, "receipt.json")
const pinned = new Date("2000-01-01T00:00:00Z")
const buildEntry = /^iyw-claw-[a-f0-9]+$/
const libraryFile =
  /^(libiyw_claw_lib-[a-f0-9]+\.(rlib|rmeta)|iyw_claw_lib-[a-f0-9]+\.d)$/

// 版本、Tauri 配置、能力声明、内置资源、辅助程序和后端源码都参与校验。
// out/ 由最终二进制独立嵌入，不能进入主库归档。
function backendInputs() {
  const files = command("git", ["ls-files", "-z", "--", "src-tauri"])
    .split("\0")
    .filter(Boolean)
    .sort()
  const ext = target.includes("windows") ? ".exe" : ""
  files.push(`src-tauri/binaries/iyw-environment-${target}${ext}`)
  return files
}

function libraryName(dependencies) {
  const prefix = `desktop-deps-v2-${target}-`
  if (
    !targets.has(target) ||
    !dependencies?.startsWith(prefix) ||
    !/^[a-f0-9]{64}-[a-f0-9]{64}$/.test(dependencies.slice(prefix.length))
  )
    throw Error("Missing exact dependency identity")
  const hash = createHash("sha256").update(dependencies)
  hash.update(readFileSync(".github/scripts/release/desktop-library.mjs"))
  for (const file of backendInputs()) {
    if (!lstatSync(file).isFile())
      throw Error(`Unexpected backend input: ${file}`)
    const bytes = readFileSync(file)
    const contents = /\/Cargo\.(toml|lock)$/.test(file)
      ? bytes.toString("utf8").replaceAll("\r\n", "\n")
      : bytes
    hash
      .update(file)
      .update("\0")
      .update(createHash("sha256").update(contents).digest())
  }
  return `desktop-library-v1-${target}-${hash.digest("hex")}`
}

async function prepare() {
  const dependencies = env.EXPECTED_CACHE
  const name = libraryName(dependencies)
  writeFileSync(identity, JSON.stringify({ name, dependencies }))
  if (env.EXACT_DEPENDENCIES !== "true") return
  const item = await exactArchive(name)
  if (!item) return
  output("artifact", item.id)
  output("run", item.workflow_run.id)
  console.log(
    `[desktop-library] ${target} matched preview ${item.workflow_run.id}`
  )
}

function collectEntries(directory, path, folder) {
  const files = join(directory, path)
  if (!existsSync(files)) return []
  const valid = folder === "deps" ? libraryFile : buildEntry
  return readdirSync(files)
    .filter((name) => valid.test(name))
    .filter(
      (name) =>
        folder !== ".fingerprint" || libraryFingerprint(join(files, name))
    )
    .map((name) => join(path, name))
}

function entries(directory) {
  const result = []
  for (const profile of ["release", `${target}/release`]) {
    for (const folder of ["build", ".fingerprint", "deps"]) {
      result.push(...collectEntries(directory, join(profile, folder), folder))
    }
  }
  if (!result.some((path) => path.startsWith(target) && path.endsWith(".rlib")))
    throw Error("Desktop library not found")
  return result
}

function libraryFingerprint(path) {
  return readdirSync(path).some((file) =>
    [
      "lib-iyw_claw_lib",
      "build-script-build-script-build",
      "run-build-script-build-script-build",
    ].includes(file)
  )
}

function expectedName() {
  const { name, dependencies } = JSON.parse(readFileSync(identity, "utf8"))
  if (libraryName(dependencies) !== name) throw Error("Desktop backend changed")
  return name
}

// tar 通过文件描述符传递归档，避免 Git Bash 将 Windows 盘符当成远程主机。
function runTar(mode, directory, paths = []) {
  const writing = mode === "save"
  const file = openSync(archive, writing ? "w" : "r")
  const options = writing
    ? ["-cf", "-", "--exclude=tauri-codegen-assets", ...paths]
    : ["-xf", "-"]
  try {
    execFileSync(
      "tar",
      options.map((s) => s.replaceAll("\\", "/")),
      {
        cwd: directory,
        stdio: writing
          ? ["ignore", file, "inherit"]
          : [file, "ignore", "inherit"],
      }
    )
  } finally {
    closeSync(file)
  }
}

async function save() {
  if (!existsSync(identity) || existsSync(receipt)) return
  const name = expectedName()
  mkdirSync(cache, { recursive: true })
  runTar("save", root, entries(root))
  writeFileSync(
    receipt,
    JSON.stringify({ name, digest: await sha256(archive) })
  )
  output("name", name)
}

function pinVerifiedInputs() {
  const dirs = new Set()
  for (const file of backendInputs()) {
    utimesSync(file, pinned, pinned)
    for (let dir = dirname(file); dir !== "."; dir = dirname(dir)) dirs.add(dir)
  }
  for (const dir of dirs) utimesSync(dir, pinned, pinned)
}

async function restore() {
  const saved = JSON.parse(readFileSync(receipt, "utf8"))
  if (saved.name !== expectedName() || saved.digest !== (await sha256(archive)))
    throw Error("Desktop library identity or digest mismatch")
  const staging = mkdtempSync(join(root, "library-"))
  runTar("restore", staging)
  const paths = entries(staging)
  if (paths.some((path) => existsSync(join(root, path))))
    throw Error("Unexpected desktop output in dependency archive")
  // 保留 Cargo 自身的新鲜度检查。只固定已完整匹配的源文件时间，不还原 bin 指纹。
  pinVerifiedInputs()
  // 最后放入指纹，归档恢复意外中断时让 Cargo 重新编译。
  for (const path of paths.sort(
    (a, b) =>
      Number(a.includes(".fingerprint")) - Number(b.includes(".fingerprint"))
  ))
    renameSync(join(staging, path), join(root, path))
  console.log(
    `[desktop-library] restored ${target}, Cargo will validate the library`
  )
}

const actions = { prepare, restore, save }
const action = actions[process.argv[2]]
if (!action) throw Error("Expected prepare, restore or save")
await action()
