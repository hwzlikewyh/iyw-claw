import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { createReadStream, mkdirSync, readFileSync, statSync } from "node:fs"
import { join } from "node:path"

const BASE = "https://gateway.iyw.cn/iyw-fusion-api"
const RELEASE_API = BASE + "/release-ci/v1/app-releases"
const VERSION = process.env.FUSION_VERSION
const RELEASE_ID = process.env.FUSION_RELEASE_ID
const REPO = process.env.GITHUB_REPOSITORY || "hwzlikewyh/iyw-claw"
const TAG = "v" + VERSION
const WAIT_INTERVAL = 30_000
const WAIT_LIMIT = 100

function assertInput() {
  if (!/^\d+\.\d+\.\d+$/.test(VERSION || ""))
    throw new Error("version must be stable x.y.z")
  if (!/^[1-9]\d*$/.test(RELEASE_ID || ""))
    throw new Error("release_id must be positive")
  if (!/^[a-f0-9]{64}$/.test(process.env.FUSION_RELEASE_TOKEN || ""))
    throw new Error("Fusion release token is unavailable")
  if (!process.env.FUSION_ACCESS_TOKEN || !process.env.FUSION_ADMIN_TOKEN)
    throw new Error("Fusion admin credentials are unavailable")
}

function run(command, args, options = {}) {
  return execFileSync(command, args, {
    encoding: "utf8",
    windowsHide: true,
    timeout: options.timeout || 120_000,
    maxBuffer: 8 * 1024 * 1024,
    env: process.env,
    ...options,
  })
}

function curlJson(path, method = "GET", body = undefined, releaseCi = true) {
  const args = [
    "--silent",
    "--show-error",
    "--fail-with-body",
    "--connect-timeout",
    "30",
    "--max-time",
    "90",
    "--request",
    method,
  ]
  if (releaseCi) {
    args.push("--header", "X-IYW-Release-Token: " + process.env.FUSION_RELEASE_TOKEN)
  } else {
    args.push(
      "--header",
      "token: " + process.env.FUSION_ACCESS_TOKEN,
      "--header",
      "admin-token: " + process.env.FUSION_ADMIN_TOKEN,
      "--header",
      "X-IYW-Admin-Actor: github-actions-fusion-release",
    )
  }
  if (body !== undefined) {
    args.push(
      "--header",
      "Content-Type: application/json",
      "--data-binary",
      JSON.stringify(body),
    )
  }
  const endpoint = releaseCi ? RELEASE_API + path : BASE + path
  args.push(endpoint)
  const result = JSON.parse(run("curl.exe", args))
  if (result.code !== 1) {
    const error = result.data?.errorCode || result.data?.error?.code || result.message
    throw new Error("Fusion request failed: " + error)
  }
  return result.data
}

async function hashFile(path) {
  const hash = createHash("sha256")
  for await (const chunk of createReadStream(path)) hash.update(chunk)
  return hash.digest("hex")
}

function githubJson(path) {
  const args = [
    "--proxy",
    "http://127.0.0.1:7890",
    "--silent",
    "--show-error",
    "--fail-with-body",
    "--connect-timeout",
    "30",
    "--max-time",
    "90",
    "--header",
    "Authorization: Bearer " + process.env.GH_TOKEN,
    "--header",
    "Accept: application/vnd.github+json",
    "https://api.github.com" + path,
  ]
  return JSON.parse(run("curl.exe", args))
}

async function downloadGithubAsset(asset, path) {
  if (!asset || !/^sha256:[a-f0-9]{64}$/.test(asset.digest || ""))
    throw new Error("GitHub asset digest is missing")
  const args = [
    "--proxy",
    "http://127.0.0.1:7890",
    "--silent",
    "--show-error",
    "--fail",
    "--location",
    "--retry",
    "5",
    "--retry-all-errors",
    "--continue-at",
    "-",
    "--connect-timeout",
    "30",
    "--max-time",
    "1800",
    "--speed-limit",
    "1024",
    "--speed-time",
    "60",
    "--header",
    "Authorization: Bearer " + process.env.GH_TOKEN,
    "--header",
    "Accept: application/octet-stream",
    "--output",
    path,
    "https://api.github.com/repos/" + REPO + "/releases/assets/" + asset.id,
  ]
  run("curl.exe", args, { timeout: 31 * 60 * 1000, stdio: "inherit" })
  if (statSync(path).size !== asset.size || "sha256:" + await hashFile(path) !== asset.digest)
    throw new Error("Downloaded GitHub asset failed digest verification: " + asset.name)
}

async function downloadSource() {
  const dir = join(process.env.RUNNER_TEMP, "fusion-" + VERSION)
  mkdirSync(dir, { recursive: true })
  const release = githubJson("/repos/" + REPO + "/releases/tags/" + TAG)
  const fileName = "iyw-claw_" + VERSION + "_x64-setup.exe"
  const path = join(dir, fileName)
  const signaturePath = path + ".sig"
  const assets = release.assets.filter((asset) => asset.name === fileName)
  const signatures = release.assets.filter((asset) => asset.name === fileName + ".sig")
  if (release.tag_name !== TAG || release.draft || release.prerelease || assets.length !== 1 || signatures.length !== 1)
    throw new Error("Expected published stable GitHub release and unique installer")
  const asset = assets[0]
  await downloadGithubAsset(asset, path)
  await downloadGithubAsset(signatures[0], signaturePath)
  const signature = readFileSync(signaturePath, "utf8").trim()
  const decodedSignature = signature.startsWith("untrusted comment:")
    ? signature
    : Buffer.from(signature, "base64").toString("utf8").trim()
  if (statSync(path).size !== asset.size || "sha256:" + await hashFile(path) !== asset.digest)
    throw new Error("Downloaded Windows installer failed GitHub digest verification")
  if (!decodedSignature.startsWith("untrusted comment:"))
    throw new Error("Windows updater signature is invalid")
  return { path, fileName, signature, size: asset.size, sha256: asset.digest.slice(7) }
}

function assertRelease(release) {
  if (
    release.id !== RELEASE_ID ||
    release.productKey !== "iyw-claw" ||
    release.version !== VERSION ||
    release.channel !== "stable" ||
    release.updatePolicy !== "optional" ||
    release.rolloutMode !== "manual" ||
    release.rolloutBasisPoints !== 100 ||
    !["draft", "published"].includes(release.status)
  ) {
    throw new Error("Fusion release identity or rollout policy mismatch")
  }
}

async function uploadToTos(ticket, file) {
  if (ticket.method !== "PUT" || !ticket.url.startsWith("https://"))
    throw new Error("Invalid TOS upload ticket")
  const args = [
    "--proxy",
    "http://127.0.0.1:7890",
    "--silent",
    "--show-error",
    "--fail-with-body",
    "--connect-timeout",
    "30",
    "--max-time",
    "1800",
    "--speed-limit",
    "1024",
    "--speed-time",
    "60",
    "--request",
    "PUT",
    "--upload-file",
    file.path,
  ]
  for (const [key, value] of Object.entries(ticket.headers || {}))
    args.push("--header", key + ": " + value)
  args.push(ticket.url)
  run("curl.exe", args, { timeout: 31 * 60 * 1000, stdio: "inherit" })
}

function matchingArtifact(artifacts, file) {
  const matches = artifacts.filter(
    (artifact) =>
      artifact.target === "windows" &&
      artifact.arch === "x86_64" &&
      artifact.packageKind === "nsis",
  )
  if (matches.length > 1) throw new Error("Fusion release has duplicate Windows x64 artifacts")
  return matches[0] || null
}

async function removeStaleUpload(artifact) {
  const path = "/admin/api/app-releases/" + RELEASE_ID + "/artifacts/" + artifact.id
  const result = JSON.parse(run("curl.exe", [
    "--silent",
    "--show-error",
    "--fail-with-body",
    "--connect-timeout",
    "30",
    "--max-time",
    "90",
    "--request",
    "DELETE",
    "--header",
    "token: " + process.env.FUSION_ACCESS_TOKEN,
    "--header",
    "admin-token: " + process.env.FUSION_ADMIN_TOKEN,
    "--header",
    "X-IYW-Admin-Actor: github-actions-fusion-release",
    BASE + path,
  ]))
  if (result.code !== 1) throw new Error("Could not remove stale upload reservation")
}

async function waitForVerifiedArtifact(file) {
  const query = "?releaseId=" + RELEASE_ID + "&version=" + VERSION
  for (let attempt = 1; attempt <= WAIT_LIMIT; attempt++) {
    const detail = curlJson("/detail" + query)
    assertRelease(detail.release)
    const artifact = matchingArtifact(detail.artifacts || [], file)
    if (!artifact) throw new Error("Windows x64 upload reservation disappeared")
    if (artifact.status === "ready") {
      if (artifact.sha256 !== file.sha256 || artifact.size !== file.size)
        throw new Error("Verified Windows artifact differs from GitHub source")
      return
    }
    if (artifact.status === "failed") throw new Error("Fusion verifier rejected the Windows installer")
    if (artifact.status !== "uploading") throw new Error("Unexpected artifact state " + artifact.status)
    console.log("[fusion-release] waiting for protected verification " + attempt + "/" + WAIT_LIMIT)
    await new Promise((resolve) => setTimeout(resolve, WAIT_INTERVAL))
  }
  throw new Error("Fusion verification receipt did not arrive within the wait window")
}

async function prepareArtifact(file) {
  const query = "?releaseId=" + RELEASE_ID + "&version=" + VERSION
  const detail = curlJson("/detail" + query)
  assertRelease(detail.release)
  const existing = matchingArtifact(detail.artifacts || [], file)
  if (existing?.status === "ready") {
    if (existing.sha256 !== file.sha256 || existing.size !== file.size)
      throw new Error("Existing verified Windows artifact differs from GitHub source")
    console.log("[fusion-release] Windows x64 artifact is already verified")
    return
  }
  if (existing) {
    if (existing.fileName !== file.fileName || existing.size !== file.size)
      throw new Error("Existing Windows upload reservation differs from source")
    await removeStaleUpload(existing)
  }
  const initialized = curlJson("/artifacts/init" + query, "POST", {
    runtime: "desktop",
    target: "windows",
    arch: "x86_64",
    packageKind: "nsis",
    fileName: file.fileName,
    contentType: "application/octet-stream",
    size: file.size,
    sha256: file.sha256,
    signature: file.signature,
  })
  if (!initialized.artifact?.id || !initialized.upload?.url || initialized.upload.method !== "PUT")
    throw new Error("Fusion did not return a valid Windows upload ticket")
  console.log("[fusion-release] uploading Windows x64 installer through the signing runner proxy")
  await uploadToTos(initialized.upload, file)
}

async function verifyPublicUpdate() {
  const url = BASE + "/app-updates/v1/check/windows/x86_64/0.1.449?reason=manual"
  const output = run("curl.exe", ["--silent", "--show-error", "--fail", "--connect-timeout", "30", "--max-time", "90", url])
  const response = JSON.parse(output)
  const update = response.data || response
  if (update.version !== VERSION || String(update.release_id || update.releaseId) !== RELEASE_ID)
    throw new Error("Fusion Windows update catalog did not return 0.1.451")
}

async function publish() {
  const file = await downloadSource()
  await prepareArtifact(file)
  await waitForVerifiedArtifact(file)
  const query = "?releaseId=" + RELEASE_ID + "&version=" + VERSION
  const beforePublish = curlJson("/detail" + query)
  assertRelease(beforePublish.release)
  if (beforePublish.release.status === "draft") curlJson("/publish" + query, "POST", {})
  const published = curlJson("/detail" + query)
  if (published.release.status !== "published") throw new Error("Fusion publish was not confirmed")
  await verifyPublicUpdate()
  console.log("[fusion-release] Published " + VERSION + " for Windows x64, release=" + RELEASE_ID)
}

assertInput()
await publish()

