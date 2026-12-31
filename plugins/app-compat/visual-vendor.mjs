import { createHash } from "node:crypto"
import { readFile, writeFile } from "node:fs/promises"
import path from "node:path"

const digest = (value) => createHash("sha256").update(value).digest("hex")

async function restoreFile(dir, name, expected) {
  if (!/^[a-zA-Z0-9_.-]+$/u.test(name) || name.startsWith("."))
    throw Error("Invalid vendor path")
  const file = path.join(dir, name)
  const bytes = await readFile(file)
  if (digest(bytes) === expected) return
  let text = bytes.toString("utf8").replaceAll("\r\n", "\n")
  // 官方 Windows 分发包丢失了 Lucide 1.17.0 末尾的 sourceMappingURL。
  if (name === "lucide-1.17.0.js" && digest(text) !== expected)
    text += "//# sourceMappingURL=lucide.js.map\n"
  if (digest(text) !== expected)
    throw Error("Upstream digest mismatch for " + name)
  await writeFile(file, text)
}

export async function restoreVendorFiles(dir) {
  const manifest = JSON.parse(
    await readFile(path.join(dir, "manifest.json"), "utf8")
  )
  for (const item of manifest.resources) {
    await restoreFile(dir, item.file, item.sha256)
    await restoreFile(dir, item.licenseFile, item.licenseSha256)
  }
}
