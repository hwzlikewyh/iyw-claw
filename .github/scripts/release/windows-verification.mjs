import { execFileSync } from "node:child_process"
import { readFileSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"
import {
  downloadReleaseFile,
  requireReleaseSource,
  sha256,
} from "./github-assets.mjs"
import { verifyMinisign } from "./verify-minisign.mjs"

const env = process.env
const target = "x86_64-pc-windows-msvc"
const root = join("src-tauri", "target", target, "release")
const version = JSON.parse(readFileSync("package.json", "utf8")).version
const prefix = `iyw-claw_${version}_x64-`
const installer = prefix + "setup.exe"
const payload = prefix + "app-payload.zip"
const manifestName = "windows-verification.json"
const context = {
  repo: env.GITHUB_REPOSITORY,
  releaseId: env.RELEASE_ID,
  tag: `v${version}`,
  sourceRef: env.SOURCE_REF,
}
const runId = env.VERIFICATION_RUN_ID || env.GITHUB_RUN_ID

function checkIdentity() {
  const head = execFileSync("git", ["rev-parse", "HEAD"], {
    encoding: "utf8",
  }).trim()
  if (head !== context.sourceRef || !/^[1-9]\d*$/.test(context.releaseId ?? ""))
    throw Error("Unexpected Windows verification source or draft")
  if (!/^[1-9]\d*$/.test(runId ?? "") || !/^\d+\.\d+\.\d+$/.test(version))
    throw Error("Unexpected Windows verification run or version")
}

// 签名机只交接本次签名文件的摘要，原件由草稿按版本提供。
async function record() {
  if (env.RELEASE_TAG !== context.tag || env.TAURI_TARGET_TRIPLE !== target)
    throw Error("Windows signing input changed")
  const setup = join(env.RUNNER_TEMP, `release-assets-${target}`, installer)
  const archive = join(root, "bundle", "direct", payload)
  const hashes = {
    [installer]: await sha256(setup),
    [payload]: await sha256(archive),
    application: await sha256(join(root, "iyw-claw.exe")),
    helper: await sha256(
      join("src-tauri", "binaries", `iyw-environment-${target}.exe`)
    ),
    runtime: await sha256(
      join("src-tauri", "resources", "xinghe-worker", "runtime.json")
    ),
  }
  const metadata = { ...context, runId, target, hashes }
  writeFileSync(join(env.RUNNER_TEMP, manifestName), JSON.stringify(metadata))
}

function signedAsset(release, name) {
  const matches = release.assets.filter((asset) => asset.name === name)
  const asset = matches[0]
  if (matches.length !== 1 || asset.state !== "uploaded" || !(asset.size > 0))
    throw Error(`Missing or ambiguous signed asset: ${name}`)
  return asset
}

async function download(release, name, expected) {
  const asset = signedAsset(release, name)
  if (asset.digest !== `sha256:${expected}`)
    throw Error(`Signed bytes changed: ${name}`)
  const dir = join(root, "bundle", name === installer ? "nsis" : "direct")
  const file = await downloadReleaseFile(context, asset, dir)
  const sig = await downloadReleaseFile(
    context,
    signedAsset(release, name + ".sig"),
    dir
  )
  const config = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"))
  const key = Buffer.from(config.plugins.updater.pubkey, "base64")
    .toString("utf8")
    .split(/\r?\n/)
    .find((line) => line.startsWith("RW"))
  await verifyMinisign(file, readFileSync(sig, "utf8"), key)
  return file
}

async function restore() {
  if (env.RUNNER_ENVIRONMENT !== "github-hosted")
    throw Error("Windows verification requires a disposable hosted runner")
  const record = JSON.parse(
    readFileSync(join("src-tauri", manifestName), "utf8")
  )
  for (const [key, value] of Object.entries({ ...context, target, runId })) {
    if (record[key] !== value)
      throw Error(`Verification identity mismatch: ${key}`)
  }
  const release = requireReleaseSource(context)
  if (release.target_commitish !== context.sourceRef)
    throw Error("Windows draft does not match the build commit")
  await download(release, installer, record.hashes[installer])
  const zip = await download(release, payload, record.hashes[payload])
  const script = join(
    dirname(fileURLToPath(import.meta.url)),
    "restore-signed-input.ps1"
  )
  execFileSync(
    "pwsh",
    ["-NoProfile", "-NonInteractive", "-File", script, zip],
    {
      stdio: "inherit",
      windowsHide: true,
      env: { ...env, GH_TOKEN: undefined },
    }
  )
}

checkIdentity()
if (process.argv[2] === "record") await record()
else if (process.argv[2] === "restore") await restore()
else throw Error("Expected record or restore")
