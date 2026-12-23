import { createHash } from "node:crypto"
import { readFileSync, writeFileSync } from "node:fs"
import { join } from "node:path"

const current = join(process.env.RUNNER_TEMP ?? ".", "desktop-sources.json")
const digestLength = 64
const manifestPath =
  /^(?:harness\/codex\/patches|src-tauri\/vendor)\/[^/]+\/Cargo\.toml$/

function componentRoots(files) {
  const roots = [
    ["iyw-db-schema", "src-tauri/db-schema/"],
    ["iyw-db-schema", "src-tauri/src/db/entities/"],
    ["iyw-db-schema", "src-tauri/src/db/migration/"],
    ["iyw-share-core", "src-tauri/share-core/"],
    ["iyw-codex-harness", "harness/codex/src/"],
  ]
  for (const path of files.filter((file) => manifestPath.test(file))) {
    // 仅识别明确的包名。未知格式保留在共享摘要中，两个 windows-link 共用一组。
    const section = readFileSync(path, "utf8").match(/^\[package\]\s*$([^[]*)/m)
    const name = section?.[1].match(/^name\s*=\s*"([\w-]+)"\s*$/m)?.[1]
    if (name) roots.push([name, path.slice(0, -"Cargo.toml".length)])
  }
  return roots
}

export function componentSources(files) {
  const entries = componentRoots(files)
  const hashes = new Map(
    ["shared", ...entries.map(([name]) => name)].map((name) => [
      name,
      createHash("sha256"),
    ])
  )
  function add(path, content) {
    const component = entries.find(([, directory]) =>
      path.startsWith(directory)
    )
    const name = path.endsWith("Cargo.toml")
      ? "shared"
      : (component?.[0] ?? "shared")
    hashes.get(name).update(path).update("\0").update(content).update("\0")
  }
  function save() {
    const result = Object.fromEntries(
      [...hashes].map(([name, hash]) => [name, hash.digest("hex")])
    )
    const manifest = JSON.stringify(result)
    writeFileSync(current, manifest)
    return digest(manifest)
  }
  return { add, save }
}

function digest(manifest) {
  return createHash("sha256").update(manifest).digest("hex")
}

function readManifest(file, expected) {
  const text = readFileSync(file, "utf8")
  if (digest(text) !== expected)
    throw Error("Dependency source identity mismatch")
  return JSON.parse(text)
}

export function sharedDigest(source) {
  return readManifest(current, source).shared
}

export function exclusions(directory, expected, restored) {
  const before = readManifest(
    join(directory, "sources.json"),
    restored.slice(-digestLength)
  )
  const after = readManifest(current, expected.slice(-digestLength))
  if (
    before.shared !== after.shared ||
    restored.slice(0, -digestLength) !== expected.slice(0, -digestLength)
  )
    throw Error("Shared Cargo inputs changed")
  // 排除发生变化的包及其指纹，由 Cargo 传播下游的重新编译要求。
  const changed = Object.keys(after).filter(
    (name) => before[name] !== after[name]
  )
  const patterns = changed.flatMap((name) => {
    const library = name.replaceAll("-", "_")
    return [`*/${name}-*`, `*/${library}-*`, `*/lib${library}-*`]
  })
  writeFileSync(join(directory, "exclude"), patterns.join("\n"))
  if (changed.length)
    console.log(`[desktop-deps] rebuild ${changed.join(", ")}`)
}
