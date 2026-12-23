import { execFileSync } from "node:child_process"
import { mkdtempSync, rmdirSync, unlinkSync, existsSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"
import { actionsApi, previewArtifact, trustedPreview } from "./preview-run.mjs"

const env = process.env
const gitId = /^[0-9a-f]{40}$/
const releaseOnly = new Set([
  ".github/workflows/release.yml",
  "docs/release-desktop.md",
  "docs/desktop-component-cache.md",
])

function git(args, index) {
  return execFileSync("git", args, {
    encoding: "utf8",
    env: index ? { ...env, GIT_INDEX_FILE: index } : env,
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: true,
  }).trimEnd()
}

// 临时索引只还原发布调度与说明文件，版本文件仍取自本次发布的完整 Git 树。
export function matchingTree(sha, releaseTree) {
  if (!gitId.test(sha) || !gitId.test(releaseTree)) return
  if (
    git(["rev-parse", "HEAD"]) !== env.GITHUB_SHA ||
    git(["write-tree"]) !== releaseTree
  )
    return
  git(["merge-base", "--is-ancestor", sha, "HEAD"])
  const changes = git([
    "diff",
    "--no-renames",
    "--name-only",
    "-z",
    sha,
    "HEAD",
  ])
    .split("\0")
    .filter(Boolean)
  if (!changes.length || !changes.every((path) => releaseOnly.has(path))) return
  const dir = mkdtempSync(join(tmpdir(), "release-input-"))
  const index = join(dir, "index")
  try {
    git(["read-tree", releaseTree], index)
    git(["restore", "--staged", "--source", sha, "--", ...changes], index)
    return git(["write-tree"], index)
  } finally {
    if (existsSync(index)) unlinkSync(index)
    rmdirSync(dir)
  }
}

function eligible(run) {
  return (
    trustedPreview(run) &&
    Number.isSafeInteger(run.id) &&
    run.conclusion === "success" &&
    run.status === "completed" &&
    run.head_sha !== env.GITHUB_SHA
  )
}

function mainRelease() {
  return (
    env.GITHUB_EVENT_NAME === "workflow_dispatch" &&
    env.GITHUB_REF === "refs/heads/main" &&
    env.GITHUB_WORKFLOW === "Release"
  )
}

export async function completedPreview() {
  if (!mainRelease() || env.EXISTING_SOURCE) return
  const page = await actionsApi(
    "workflows/build-cache-probe.yml/runs?branch=main&event=push&per_page=1"
  )
  const run = page.workflow_runs[0]
  if (!eligible(run)) return
  const tree = matchingTree(run.head_sha, env.RELEASE_TREE)
  if (!tree) return
  const frontend = await previewArtifact(run, `cache-probe-frontend-${tree}`)
  if (!frontend) return
  const match = {
    run: run.id,
    sha: run.head_sha,
    tree,
    release: env.RELEASE_TREE,
  }
  return { frontend, match }
}

function validReference(match, current) {
  return (
    match.release === current.source &&
    gitId.test(match.tree) &&
    gitId.test(match.sha) &&
    Number.isSafeInteger(match.run) &&
    match.run > 0
  )
}

// 只读已完成的主线预热。实际 out、资源、工具链仍由当前执行机重新求摘要。
export async function compatibleExecutable(current, identity) {
  if (!mainRelease() || !env.IYW_DESKTOP_PREVIEW) return
  const match = JSON.parse(env.IYW_DESKTOP_PREVIEW)
  if (!validReference(match, current)) return
  const run = await actionsApi(`runs/${match.run}`)
  if (!eligible(run) || run.id !== match.run || run.head_sha !== match.sha)
    return
  const inputs = await identity(match)
  const name = `compiled-desktop-${current.target}-${inputs.digest}`
  const item = await previewArtifact(run, name)
  if (item) return { item, inputs }
}
