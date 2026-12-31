import { createHash } from "node:crypto"
import { brotliCompressSync, constants } from "node:zlib"
import {
  lstatSync,
  mkdirSync,
  readFileSync,
  realpathSync,
  readdirSync,
  writeFileSync,
} from "node:fs"
import { join, posix } from "node:path"
import { adaptFile } from "./adapt.mjs"

const sha = (bytes) => createHash("sha256").update(bytes).digest("hex")
const blockBytes = 8 * 1024 * 1024
const maxFileBytes = 48 * 1024 * 1024
const quality = 5
const tools = [
  "playwright-core",
  "@mediapipe/tasks-vision",
  "onnxruntime-web",
  "@shiguredo/rnnoise-wasm",
  "sax",
]
const excluded = new Set([
  "scripts",
  "node_modules",
  "test",
  "tests",
  ".git",
  ".DS_Store",
  "fixtures",
])
const omit =
  /(?:^tsconfig.*[.]json$|[.]test[.][cm]?[jt]sx?$|[.](?:exe|com|sh|cmd|bat|ps1|dll|so|node|mp3|wav|flac|ogg|m4a|map)$)/iu

function walk(roots, dir, key) {
  const folder = join(dir, key)
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    if (excluded.has(entry.name) || omit.test(entry.name)) continue
    const rel = posix.join(key, entry.name)
    if (entry.isDirectory()) walk(roots, dir, rel)
    else if (entry.isFile()) roots.set(rel, join(folder, entry.name))
    else throw Error("Unexpected source link " + rel)
  }
}

function rootFiles(src, dist) {
  const result = new Map()
  const module = join(src, "packages/openfilm")
  for (const dir of ["bin", "src", "studio/server", "models/vision", "library"])
    walk(result, module, dir)
  walk(result, dist, "studio/ui/dist")
  walk(result, src, "plugins")
  for (const file of [
    "README.md",
    "package.json",
    "openfilm.schema.json",
    "SYSTEM_PROMPT.md",
    "LICENSE",
    "product.json",
    "studio/client.mjs",
    "studio/plugin-command.mjs",
    "THIRD_PARTY_NOTICES.md",
    "TRADEMARK.md",
  ])
    result.set(file, join(module, file))
  for (const key of result.keys()) if (!runtimeFile(key)) result.delete(key)
  return result
}

function runtimeFile(key) {
  if (key.startsWith("library/"))
    return !/^library\/(voices\/|pairs\/|models\/|vectors[.])/u.test(key)
  if (!key.startsWith("plugins/")) return true
  if (key.endsWith("/recording.mp4") || key.includes("/src/")) return false
  if (/[.](?:tsx?|jsx)$/u.test(key)) return false
  return true
}

function vendorFiles(name, key) {
  if (name === "playwright-core") return !/^(?:types|bin)\//u.test(key)
  if (name === "onnxruntime-web")
    return (
      !key.includes("/") ||
      /^dist\/ort(?:[.]node[.]min[.]js|[.]webgpu[.]bundle[.]min[.]mjs|-wasm-simd-threaded[.](?:jsep|jspi|asyncify)[.](?:mjs|wasm))$/u.test(
        key
      )
    )
  if (name === "@mediapipe/tasks-vision")
    return (
      !key.includes("/") || key.startsWith("wasm/vision_wasm_module_internal.")
    )
  return true
}

function addVendors(files, dist, versions) {
  for (const name of tools) {
    const root = realpathSync(join(dist, "node_modules", name))
    const meta = JSON.parse(readFileSync(join(root, "package.json"), "utf8"))
    if (meta.name !== name || meta.version !== versions[name])
      throw Error("Dependency mismatch " + name)
    const items = new Map()
    walk(items, root, "")
    for (const [key, file] of items) {
      if (vendorFiles(name, key))
        files.set(posix.join("node_modules", name, key), file)
    }
  }
}

function dump(block, dest, blocks) {
  const name = String(blocks.length) + ".br"
  const body = brotliCompressSync(Buffer.concat(block.data), {
    params: { [constants.BROTLI_PARAM_QUALITY]: quality },
  })
  writeFileSync(join(dest, name), body, { flag: "wx" })
  blocks.push({ name, sha: sha(body), files: block.files })
}

function pack(files, dest) {
  const blocks = [],
    names = new Set()
  const fresh = () => ({ bytes: 0, data: [], files: [] })
  let block = fresh()
  mkdirSync(dest)
  for (const path of [...files.keys()].sort()) {
    const file = files.get(path)
    if (
      names.has(path.toLowerCase()) ||
      !lstatSync(file).isFile() ||
      /[\\:\x00-\x1f]/u.test(path)
    )
      throw Error("Invalid Studio file " + path)
    names.add(path.toLowerCase())
    const data = adaptFile(path, readFileSync(file))
    if (data.length > maxFileBytes) throw Error("Oversized Studio file " + path)
    if (block.bytes > 0 && block.bytes + data.length > blockBytes) {
      dump(block, dest, blocks)
      block = fresh()
    }
    block.data.push(data)
    // 按 npm 安装后的层级放置，插件可用 openfilm/* 解析同一内核。
    block.files.push({
      path: "node_modules/openfilm/" + path,
      bytes: data.length,
      sha: sha(data),
    })
    block.bytes += data.length
  }
  if (block.files.length) dump(block, dest, blocks)
  writeFileSync(join(dest, "files.json"), JSON.stringify(blocks) + "\n", {
    flag: "wx",
  })
  console.log("Studio files", names.size, "blocks", blocks.length)
}

export function packStudio({ src, dist, old, dest, meta }) {
  const files = rootFiles(src, dist)
  files.set("src/fusion-start-lock.mjs", join(old, "src/fusion-start-lock.mjs"))
  addVendors(files, dist, meta.dependencies)
  pack(files, join(dest, "studio-runtime"))
}
