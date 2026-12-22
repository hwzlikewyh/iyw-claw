import { createHash } from "node:crypto"
import { readFileSync, writeFileSync } from "node:fs"
import { join } from "node:path"

const roots = {
  "iyw-office-engine": "src-tauri/vendor/officecli-embedded/",
  "iyw-share-core": "src-tauri/share-core/",
  "qdrant-edge": "harness/codex/patches/qdrant-edge/",
  "sacp-tokio": "src-tauri/vendor/sacp-tokio/",
  "iyw-codex-harness": "harness/codex/src/",
}
const entries = Object.entries(roots)
const current = join(process.env.RUNNER_TEMP ?? ".", "desktop-sources.json")
const digestLength = 64

export function componentSources() {
  const hashes = new Map(
    ["shared", ...Object.keys(roots)].map((name) => [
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
  const changed = Object.keys(roots).filter(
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
