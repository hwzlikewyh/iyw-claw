import { execFile, execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { createReadStream, existsSync, mkdirSync, statSync } from "node:fs"
import { basename, join } from "node:path"
import { setTimeout as delay } from "node:timers/promises"
import { promisify } from "node:util"

const runFile = promisify(execFile)

const COMMAND_TIMEOUT = 20 * 60 * 1000
const DOWNLOAD_TIMEOUT = 5 * 60 * 1000
const DOWNLOAD_ATTEMPTS = 3
const DOWNLOAD_RETRY_DELAY = 5000
const UPLOAD_TIMEOUT = 5 * 60 * 1000
const UPLOAD_ATTEMPTS = 3
const UPLOAD_RETRY_DELAY = 5000

function ghOptions(options) {
  return {
    encoding: "utf8",
    windowsHide: true,
    timeout: COMMAND_TIMEOUT,
    maxBuffer: 8 * 1024 * 1024,
    // A Windows runner's console enables coloured output, so `gh` wrapped the
    // JSON in ANSI escapes and every parse died on the leading ESC byte with
    // `Unexpected token '\x1b', "\x1b[1;37m{[\x1b[m..."`. Disable colour,
    // paging and prompts for the child so its stdout is always plain JSON.
    env: {
      ...process.env,
      NO_COLOR: "1",
      CLICOLOR: "0",
      CLICOLOR_FORCE: "0",
      GH_PAGER: "cat",
      GH_FORCE_TTY: "0",
      GITHUB_ACTIONS: "1",
      TERM: "dumb",
    },
    ...options,
  }
}

export function gh(args, options = {}) {
  return execFileSync("gh", args, ghOptions(options))
}

export function github(path, args = [], options = {}) {
  return parseResponse(path, gh(["api", path, ...args], options))
}

function parseResponse(path, text) {
  // `gh` on a Windows runner can emit a UTF-8 BOM. `String.trim()` does not
  // strip U+FEFF, so JSON.parse used to fail with
  // `Unexpected token '\ufeff', "{"... is not valid JSON` on the very first
  // character. Strip it before parsing and keep the raw output in the error so
  // an unexpected body is diagnosable.
  const cleaned = text.replace(/^\uFEFF/, "")
  if (!cleaned.trim()) return null
  try {
    return JSON.parse(cleaned)
  } catch (error) {
    throw new Error(
      `gh api ${path} returned invalid JSON (${error.message}); ` +
        `first 200 chars: ${cleaned.slice(0, 200)}`
    )
  }
}

export async function sha256(path) {
  const hash = createHash("sha256")
  for await (const chunk of createReadStream(path)) hash.update(chunk)
  return hash.digest("hex")
}

export function requireDraft({ repo, releaseId, tag }) {
  let release
  try {
    release = github(`repos/${repo}/releases/${releaseId}`)
  } catch (error) {
    if (!String(error.stderr).includes("HTTP 404")) throw error
    throw new Error(
      `Release #${releaseId} for ${tag} is missing or inaccessible. ` +
        "Run the complete Release workflow to obtain a new shared release ID; " +
        "do not rerun only failed jobs or recreate drafts during a build.",
      { cause: error }
    )
  }
  if (!release.draft || release.tag_name !== tag)
    throw new Error("expected matching GitHub draft release")
  return release
}

export function requireReleaseSource({ repo, releaseId, tag, sourceRef }) {
  const release = requireDraft({ repo, releaseId, tag })
  let ref
  try {
    ref = github(`repos/${repo}/git/ref/tags/${tag}`)
  } catch (error) {
    if (String(error.stderr).includes("HTTP 404") && release.prerelease &&
        /^[a-f0-9]{40}$/.test(sourceRef) && release.target_commitish === sourceRef) {
      return release
    }
    throw error
  }
  const tagObject =
    ref.object.type === "tag"
      ? github(`repos/${repo}/git/tags/${ref.object.sha}`).object
      : ref.object
  if (tagObject.type !== "commit" || tagObject.sha !== sourceRef) {
    throw new Error(
      `Release source mismatch: ${tag}=${tagObject.sha}, build=${sourceRef}`
    )
  }
  return release
}

async function uploadDraftAttempt(context, path, expected) {
  const release = requireDraft(context)
  const { name, size, digest } = expected
  const existing = release.assets.filter((asset) => asset.name === name)
  if (existing.length > 1) throw new Error(`duplicate release asset: ${name}`)
  if (
    existing[0]?.state === "uploaded" &&
    existing[0].digest === digest &&
    existing[0].size === size
  )
    return existing[0]
  if (existing[0])
    github(`repos/${context.repo}/releases/assets/${existing[0].id}`, [
      "--method",
      "DELETE",
    ])
  const endpoint = `https://uploads.github.com/repos/${context.repo}/releases/${context.releaseId}/assets?name=${encodeURIComponent(name)}`
  const { stdout } = await runFile(
    "gh",
    [
      "api",
      endpoint,
      "--method",
      "POST",
      "--header",
      "Content-Type: application/octet-stream",
      "--input",
      path,
    ],
    ghOptions({ timeout: UPLOAD_TIMEOUT })
  )
  const asset = parseResponse(endpoint, stdout)
  if (
    asset.state !== "uploaded" ||
    asset.digest !== digest ||
    asset.size !== size
  ) {
    throw new Error(`uploaded GitHub asset does not match local bytes: ${name}`)
  }
  return asset
}

export async function uploadDraftFile(context, path) {
  const expected = {
    name: basename(path),
    size: statSync(path).size,
    digest: `sha256:${await sha256(path)}`,
  }
  for (let attempt = 1; attempt <= UPLOAD_ATTEMPTS; attempt += 1) {
    try {
      console.log(
        `[release-assets] upload ${expected.name}; attempt=${attempt}/${UPLOAD_ATTEMPTS}`
      )
      return await uploadDraftAttempt(context, path, expected)
    } catch (error) {
      // 上传后连接断开时，以服务器回读摘要判断是否已完成，避免重复传输。
      const assets = requireDraft(context).assets.filter(
        (asset) => asset.name === expected.name
      )
      if (
        assets.length === 1 && assets[0].state === "uploaded" &&
        assets[0].size === expected.size && assets[0].digest === expected.digest
      )
        return assets[0]
      if (attempt === UPLOAD_ATTEMPTS) throw error
      console.warn(`[release-assets] upload incomplete for ${expected.name}; retrying`)
      await delay(UPLOAD_RETRY_DELAY)
    }
  }
}

export async function downloadReleaseFile(context, asset, directory) {
  if (
    basename(asset.name) !== asset.name ||
    /[\\/:]/.test(asset.name) ||
    !/^sha256:[a-f0-9]{64}$/.test(asset.digest || "")
  ) {
    throw new Error("invalid GitHub artifact name or digest")
  }
  mkdirSync(directory, { recursive: true })
  const path = join(directory, asset.name)
  if (
    existsSync(path) &&
    statSync(path).size === asset.size &&
    `sha256:${await sha256(path)}` === asset.digest
  )
    return path
  await downloadWithRetry(context, asset, directory)
  if (
    statSync(path).size !== asset.size ||
    `sha256:${await sha256(path)}` !== asset.digest
  ) {
    throw new Error(
      `downloaded GitHub asset failed verification: ${asset.name}`
    )
  }
  return path
}

async function downloadWithRetry(context, asset, directory) {
  const path = join(directory, asset.name)
  const args = [
    "release",
    "download",
    context.tag,
    "--repo",
    context.repo,
    "--pattern",
    asset.name,
    "--dir",
    directory,
    "--clobber",
  ]
  for (let attempt = 1; attempt <= DOWNLOAD_ATTEMPTS; attempt += 1) {
    try {
      gh(args, { stdio: "inherit", timeout: DOWNLOAD_TIMEOUT })
      return
    } catch (error) {
      // 下载完成后进程异常退出时，仍以制品摘要为准。
      if (
        existsSync(path) &&
        statSync(path).size === asset.size &&
        `sha256:${await sha256(path)}` === asset.digest
      )
        return
      if (attempt === DOWNLOAD_ATTEMPTS) throw error
      console.warn(
        `[release-download] ${asset.name}: attempt ${attempt}/${DOWNLOAD_ATTEMPTS} failed (${error.code || error.status || "unknown"}); retrying`
      )
      await delay(DOWNLOAD_RETRY_DELAY * attempt)
    }
  }
}

export function cleanupStaging(context) {
  const release = requireDraft(context)
  for (const asset of release.assets) {
    if (
      /^iyw-staging-\d+-\d+-(x86_64|i686)-(pc|win7)-windows-msvc\.zip$/.test(
        asset.name
      )
    ) {
      github(`repos/${context.repo}/releases/assets/${asset.id}`, [
        "--method",
        "DELETE",
      ])
    }
  }
}
