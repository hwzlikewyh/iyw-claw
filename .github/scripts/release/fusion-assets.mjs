import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { createReadStream, readFileSync, writeFileSync } from "node:fs"
import { join } from "node:path"

const env = process.env
const tag = `v${env.FUSION_VERSION}`
const manifest = join(env.RUNNER_TEMP, "fusion-assets.json")
const directory = "release-assets"
const downloadTimeout = 20 * 60_000
const slots = [
  ["windows/x86_64/nsis", "x64-setup.exe"],
  ["linux/x86_64/appimage", "amd64.AppImage"],
  ["darwin/x86_64/app_tar_gz", "x64.app.tar.gz"],
  ["darwin/aarch64/app_tar_gz", "aarch64.app.tar.gz"],
]

function officialAsset(assets, name) {
  const matches = assets.filter((asset) => asset.name === name)
  const file = matches[0]
  if (
    matches.length !== 1 ||
    file.state !== "uploaded" ||
    !(file.size > 0) ||
    !/^sha256:[a-f0-9]{64}$/.test(file.digest)
  )
    throw Error(`Missing or ambiguous GitHub asset: ${name}`)
  return { name, size: file.size, sha256: file.digest.slice(7) }
}

function reusable(artifacts, item) {
  const matches = artifacts.filter(
    (a) => [a.target, a.arch, a.packageKind].join("/") === item.slot
  )
  if (!matches.length) return false
  const saved = matches[0]
  if (
    matches.length !== 1 ||
    saved.fileName !== item.name ||
    saved.size !== item.size ||
    saved.runtime !== "desktop"
  )
    throw Error(`Fusion slot mismatch: ${item.slot}`)
  if (saved.status === "uploading") return false
  if (saved.status !== "ready" || saved.sha256 !== item.sha256)
    throw Error(`Fusion digest or state mismatch: ${item.slot}`)
  return true
}

async function checkFile(file) {
  const hash = createHash("sha256")
  let size = 0
  for await (const chunk of createReadStream(join(directory, file.name))) {
    hash.update(chunk)
    size += chunk.length
  }
  if (size !== file.size || hash.digest("hex") !== file.sha256)
    throw Error(`Downloaded release bytes differ: ${file.name}`)
}

async function download(artifacts) {
  if (!/^v\d+\.\d+\.\d+$/.test(tag)) throw Error("Expected stable release")
  if (!["desktop_all", "windows_x64"].includes(env.FUSION_ARTIFACT_SET))
    throw Error("Invalid Fusion artifact set")
  const args = ["--repo", env.GITHUB_REPOSITORY]
  const release = JSON.parse(
    execFileSync("gh", [
      "release",
      "view",
      tag,
      ...args,
      "--json",
      "isDraft,isPrerelease,tagName,assets",
    ])
  )
  if (
    release.tagName !== tag ||
    release.isDraft !== false ||
    release.isPrerelease !== false
  )
    throw Error("Expected a published stable GitHub release")
  const selected =
    env.FUSION_ARTIFACT_SET === "desktop_all" ? slots : slots.slice(0, 1)
  const files = []
  const expected = selected.map(([slot, suffix]) => {
    const name = `iyw-claw_${env.FUSION_VERSION}_${suffix}`
    const item = { slot, ...officialAsset(release.assets, name) }
    const signature = officialAsset(release.assets, name + ".sig")
    if (!reusable(artifacts, item)) files.push(item, signature)
    return item
  })
  writeFileSync(manifest, JSON.stringify(expected))
  if (!files.length) return
  execFileSync(
    "gh",
    [
      "release",
      "download",
      tag,
      ...args,
      "--dir",
      directory,
      ...files.flatMap((file) => ["--pattern", file.name]),
    ],
    { stdio: "ignore", timeout: downloadTimeout }
  )
  await Promise.all(files.map(checkFile))
}

const artifacts = JSON.parse(readFileSync(0, "utf8"))
if (!Array.isArray(artifacts)) throw Error("Invalid Fusion artifact list")
if (process.argv[2] === "download") await download(artifacts)
else if (process.argv[2] === "verify") {
  const items = JSON.parse(readFileSync(manifest, "utf8"))
  if (
    items.length !==
      (env.FUSION_ARTIFACT_SET === "desktop_all" ? slots.length : 1) ||
    !items.every((item) => reusable(artifacts, item)) ||
    !artifacts.every((a) => a.status === "ready")
  )
    throw Error("Fusion draft is still waiting for protected verification")
} else throw Error("Unexpected Fusion transfer step")
