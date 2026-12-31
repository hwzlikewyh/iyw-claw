// 只从当前安装包读取资源。校验缓存的目录、内容和意外文件，再交给 Node 加载。
import { createHash } from "node:crypto"
import {
  existsSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs"
import { dirname, isAbsolute, join, relative, sep } from "node:path"
import { fileURLToPath } from "node:url"
import { brotliDecompressSync } from "node:zlib"

const digest = (data) => createHash("sha256").update(data).digest("hex")
const index = new URL("../studio-runtime/files.json", import.meta.url)
const maxBlock = 48 * 1024 * 1024

function safePath(root, key) {
  if (!key || /[\\:\x00-\x1F]/u.test(key) || isAbsolute(key))
    throw Error("剪辑台文件路径无效")
  const file = join(root, key)
  if (
    relative(root, file).split(sep).join("/") !== key ||
    key.split("/").includes("..")
  )
    throw Error("剪辑台文件超出资源目录")
  return file
}

function folder(path) {
  if (!existsSync(path)) mkdirSync(path, { recursive: true, mode: 0o700 })
  const stat = lstatSync(path)
  if (
    !stat.isDirectory() ||
    stat.isSymbolicLink() ||
    relative(path, realpathSync(path))
  )
    throw Error("剪辑台缓存目录不可重定向")
}

function* cachedFiles(folder) {
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    const file = join(folder, entry.name)
    if (entry.isSymbolicLink()) throw Error("剪辑台缓存不可包含链接")
    if (entry.isDirectory()) yield* cachedFiles(file)
    else if (entry.isFile()) yield file
    else throw Error("剪辑台缓存包含非常规文件")
  }
}

function verify(root, blocks) {
  folder(root)
  const expected = new Map(
    blocks.flatMap((block) => block.files.map((file) => [file.path, file]))
  )
  for (const file of cachedFiles(root)) {
    const path = relative(root, file).split(sep).join("/")
    const record = expected.get(path)
    if (
      !record ||
      lstatSync(file).size !== record.bytes ||
      digest(readFileSync(file)) !== record.sha
    )
      throw Error("剪辑台缓存已改变，请重新安装插件或清理对应版本的缓存")
    expected.delete(path)
  }
  if (expected.size)
    throw Error("剪辑台缓存缺少文件，请清理对应版本的缓存后重试")
}

function unpack(root, block) {
  const compressed = readFileSync(
    safePath(dirname(fileURLToPath(index)), block.name)
  )
  if (digest(compressed) !== block.sha) throw Error("剪辑台资源摘要不一致")
  const data = brotliDecompressSync(compressed, { maxOutputLength: maxBlock })
  let offset = 0
  for (const file of block.files) {
    const target = safePath(root, file.path)
    const end = offset + file.bytes,
      bytes = data.subarray(offset, end)
    if (
      !Number.isSafeInteger(end) ||
      end < offset ||
      end > data.length ||
      digest(bytes) !== file.sha
    )
      throw Error("剪辑台文件校验失败")
    mkdirSync(dirname(target), { recursive: true, mode: 0o700 })
    writeFileSync(target, bytes, { flag: "wx", mode: 0o600 })
    offset = end
  }
  if (offset !== data.length) throw Error("剪辑台资源长度不一致")
}

function prepare(base, dest, blocks) {
  const staging = mkdtempSync(join(base, ".prepare-"))
  try {
    for (const block of blocks) unpack(staging, block)
    try {
      renameSync(staging, dest)
    } catch (error) {
      if (
        !existsSync(dest) ||
        !["EPERM", "EEXIST", "ENOTEMPTY", "EACCES"].includes(error.code)
      )
        throw error
    }
  } finally {
    if (
      dirname(staging) === base &&
      !relative(base, staging).includes(sep) &&
      existsSync(staging)
    )
      rmSync(staging, { recursive: true, force: true })
  }
}

export function studioRoot(home) {
  if (!home || !isAbsolute(home))
    throw Error("请从原助理项目或会话内打开剪辑台")
  const base = join(realpathSync(home), "studio-runtime")
  folder(base)
  const data = readFileSync(index),
    blocks = JSON.parse(data)
  const dest = join(base, digest(data).slice(0, 24))
  if (!existsSync(dest)) prepare(base, dest, blocks)
  verify(dest, blocks)
  return join(dest, "node_modules/openfilm")
}
