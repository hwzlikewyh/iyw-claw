import { execFileSync } from "node:child_process"
import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync } from "node:fs"
import { basename, join } from "node:path"
import { gh, github, sha256 } from "./github-assets.mjs"
import { verifyMinisign } from "./verify-minisign.mjs"
import { packageWindowsPayload } from "../../../src-tauri/scripts/windows-payload.mjs"

const env = process.env
const root = process.cwd()
const version = env.RELEASE_VERSION
const tag = `v${version}`
const repo = env.GITHUB_REPOSITORY
const source = execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim()
const prefix = `iyw-claw_${version}_x64-`
const direct = join(root, "src-tauri/target/x86_64-pc-windows-msvc/release/bundle/direct")
const assets = join(env.RUNNER_TEMP, `signed-assets-${env.GITHUB_RUN_ID}-${env.GITHUB_RUN_ATTEMPT}`)
const config = JSON.parse(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8"))
const publicKey = Buffer.from(config.plugins.updater.pubkey, "base64").toString().trim().split(/\r?\n/).at(-1)
const sign = file => execFileSync(process.execPath,
  [join(root, "node_modules/@tauri-apps/cli/tauri.js"), "signer", "sign", file], { stdio: "inherit" })

function readRelease() {
  if (!/^\d+\.\d+\.\d+$/.test(version) || config.version !== version ||
      github(`repos/${repo}/commits/${tag}`).sha !== source) throw Error("Release source or version mismatch")
  const release = github(`repos/${repo}/releases/tags/${tag}`)
  if (release.tag_name !== tag) throw Error("Unexpected release tag")
  return release
}

async function verifyFile(file) {
  await verifyMinisign(file, readFileSync(file + ".sig", "utf8"), publicKey)
}

async function prepareSetup() {
  const file = join(assets, prefix + "setup.exe")
  copyFileSync(env.SIGNED_SETUP, file)
  if (existsSync(env.SIGNED_SETUP + ".sig")) {
    copyFileSync(env.SIGNED_SETUP + ".sig", file + ".sig")
    try { await verifyFile(file); return file } catch {
      console.log("Replacing updater signature for the verified NSIS installer")
    }
  }
  sign(file)
  await verifyFile(file)
  copyFileSync(file + ".sig", env.SIGNED_SETUP + ".sig")
  return file
}

async function prepareDirect() {
  const payload = join(direct, prefix + "app-payload.zip")
  const wizard = join(direct, prefix + "bootstrapper.exe")
  if (env.ASSETS_ONLY !== "1") {
    const output = join(assets, "payload")
    const archive = await packageWindowsPayload({ root, output, version, sourceCommit: source, webview: env.IYW_WEBVIEW2_SETUP })
    mkdirSync(direct, { recursive: true })
    copyFileSync(archive, payload)
    copyFileSync(env.IYW_UNIFIED_INSTALLER, wizard)
    for (const file of [payload, wizard]) sign(file)
  }
  if (await sha256(wizard) !== await sha256(env.IYW_UNIFIED_INSTALLER))
    throw Error("Cached bootstrapper differs from the verified standalone installer")
  for (const file of [payload, wizard]) await verifyFile(file)
  return [payload, wizard]
}

async function publish(file, release) {
  const name = basename(file)
  const digest = "sha256:" + await sha256(file)
  const size = statSync(file).size
  const matches = asset => asset.name === name && asset.state === "uploaded" && asset.digest === digest && asset.size === size
  if (release.assets.some(matches)) return
  // 传输中断时先回读，同一批重试可复用已到达 GitHub 的文件。
  for (let attempt = 1; attempt <= 3; attempt++) {
    try {
      gh(["release", "upload", tag, file, "--clobber", "--repo", repo], { stdio: "inherit" })
    } catch (error) {
      if (attempt === 3 && !readRelease().assets.some(matches)) throw error
    }
    if (readRelease().assets.some(matches)) return
  }
  throw Error(`Upload not confirmed: ${name}`)
}

const release = readRelease()
mkdirSync(assets, { recursive: true })
const files = [await prepareSetup(), ...await prepareDirect()]
for (const file of files) {
  await publish(file, release)
  await publish(file + ".sig", release)
}
