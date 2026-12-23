import { setTimeout as delay } from "node:timers/promises"
import {
  actionsApi,
  compilationTimedOut,
  findPreview,
  macPreviewLimit,
  previewArtifact,
  previewJobs,
  targetJob,
  trustedPreview,
} from "./preview-run.mjs"
import { output } from "./build-inputs.mjs"
import { github } from "./github-assets.mjs"
import recovery from "./recovery-checks.cjs"
import { failedInput, rustPassed } from "./release-jobs.mjs"

const env = process.env
const target = env.BUILD_TARGET
const tree = env.RELEASE_TREE
const pollInterval = 30_000
const warmupPollInterval = 60_000
const releaseWorkflows = [
  "release.yml",
  "release-resign-windows.yml",
  "release-verify-final.yml",
  "release-finish-staged.yml",
]

// 正式构建仍须在目标机器按完整编译输入、架构和哈希校验成品。
async function previewState(run, job) {
  if (!job || !["in_progress", "completed"].includes(job.status)) return "build"
  const step = job.steps?.find(
    (s) => s.name.startsWith("Compile application ") && s.started_at
  )
  if (!step) return job.status === "completed" ? "build" : "wait"
  const prefix = `Compile application ${tree} compiled-desktop-${target}-`
  if (
    !step.name.startsWith(prefix) ||
    !/^[0-9a-f]{64}$/.test(step.name.slice(prefix.length))
  )
    return "build"
  if (await compilationTimedOut(job, step)) return "timeout"
  if (step.conclusion === "failure") return "failure"
  if (step.status !== "completed") return "wait"
  if (step.conclusion !== "success") return "build"
  const name = step.name.split(" ").at(-1)
  if (await previewArtifact(run, name)) return "ready"
  const save = job.steps.find(
    (s) => s.name === "Preserve compiled desktop executable"
  )
  return job.status === "completed" || save?.status === "completed"
    ? "build"
    : "wait"
}

function unassignedPreview(run, job) {
  if (!job || !recovery.unassigned(job, run)) return false
  const path = `repos/${env.GITHUB_REPOSITORY}/check-runs/${job.id}/annotations?per_page=100`
  return recovery.allocationFailure(github(path, [], { timeout: pollInterval }))
}

// 原生池未接单时使用 Intel。若补建已启动，继续等同架构的预热产物。
function preferIntel({ run, jobs }) {
  if (target !== "aarch64-apple-darwin") return false
  const original = jobs.find((job) => job.name === `Compile ${target}`)
  if (
    !original?.labels?.includes("macos-15") ||
    !unassignedPreview(run, original)
  )
    return false
  const frontend = jobs.find((item) => item.name === "frontend")
  return Boolean(
    frontend?.steps?.some(
      (step) =>
        step.name === `Compile frontend ${tree}` &&
        step.conclusion === "success"
    )
  )
}

async function waitForMac() {
  const match = await findPreview()
  if (!match) return
  const first = targetJob(match.jobs, target)
  if (preferIntel(match)) {
    output("runner", "macos-15-intel")
    console.log(
      `[release-preview] native ARM64 runner unavailable in ${match.run.html_url}, using Intel`
    )
    if (
      first.name !== `Retry ${target}` ||
      !first.labels?.includes("macos-15-intel")
    )
      return
  }
  const started =
    first?.status === "in_progress" && Date.parse(first.started_at)
  const deadline = Math.min(started || Date.now(), Date.now()) + macPreviewLimit
  return followMac(match, deadline)
}

async function followMac({ run, jobs }, deadline) {
  let checked = false
  let announced = false
  while (Date.now() < deadline) {
    const job = targetJob(jobs, target)
    const state = await previewState(run, job)
    if (state !== "wait") {
      console.log(`[release-preview] ${target} ${state}: ${run.html_url}`)
      return state === "failure" ? job.html_url : undefined
    }
    if (!announced) {
      console.log(
        `[release-preview] waiting on Linux for ${target}: ${job.html_url}`
      )
      announced = true
    }
    if (!checked) {
      const releaseJobs = await previewJobs(env.GITHUB_RUN_ID)
      const failed = failedInput(releaseJobs, "prepare-frontend")
      if (failed) return failed.html_url
      checked =
        rustPassed(releaseJobs) &&
        releaseJobs.some(
          (j) => j.name === "prepare-frontend" && j.conclusion === "success"
        )
    }
    await delay(pollInterval)
    jobs = await previewJobs(run.id)
  }
  console.warn(`::warning::Preview deadline reached for ${target}`)
}

async function activeReleases() {
  const page = await actionsApi("runs?exclude_pull_requests=true&per_page=100")
  return page.workflow_runs.filter(
    (r) =>
      r.status !== "completed" &&
      releaseWorkflows.includes(r.path?.split("/").at(-1)) &&
      r.head_repository?.full_name === env.GITHUB_REPOSITORY
  )
}

// 不取消已经开始的任务。后续提交的 Mac 预热在 Linux 上排队。
async function allowWarmup(queued) {
  const deadline = Date.now() + macPreviewLimit
  while (Date.now() < deadline) {
    const runs = await activeReleases()
    if (!runs.length) return true
    if (queued) return false
    if (
      runs.some(
        (r) =>
          r.head_sha === env.GITHUB_SHA &&
          r.path === ".github/workflows/release.yml"
      )
    )
      return false
    await delay(warmupPollInterval)
    const branch = await actionsApi(
      "workflows/build-cache-probe.yml/runs?branch=main&event=push&per_page=1"
    )
    if (branch.workflow_runs[0]?.head_sha !== env.GITHUB_SHA) return false
  }
  return false
}

async function activePreview() {
  const { workflow_runs: runs } = await actionsApi(
    "workflows/build-cache-probe.yml/runs?branch=main&event=push&per_page=1"
  )
  const run = runs[0]
  if (
    !trustedPreview(run) ||
    run.head_sha !== env.GITHUB_SHA ||
    String(run.id) !== env.GITHUB_RUN_ID ||
    !["pending", "queued", "in_progress"].includes(run.status) ||
    run.conclusion ||
    String(run.run_attempt) !== env.GITHUB_RUN_ATTEMPT
  )
    return
  return run
}

async function retryWarmup() {
  const first = await recovery.observeAssignment(
    () => previewJobs(env.GITHUB_RUN_ID),
    `Compile ${target}`,
    true
  )
  if (first?.conclusion !== "cancelled") return false
  const run = await activePreview()
  if (!run) return false
  const jobs = await previewJobs(run.id)
  if (!unassignedPreview(run, first) || failedInput(jobs, "frontend"))
    return false
  return allowWarmup(true)
}

if (process.argv[2] === "retry") {
  const retry = await retryWarmup().catch(() => {
    console.warn(
      "::warning::Cannot verify Mac runner availability, skipping retry"
    )
    return false
  })
  output("retry", String(retry))
  console.log(`[release-preview] ${target} retry=${retry}`)
} else if (process.argv[2] === "release") {
  if (
    !/^(x86_64|aarch64)-apple-darwin$/.test(target) ||
    !/^[a-f0-9]{40}$/.test(tree)
  )
    throw Error("Invalid macOS release target or tree")
  const failed = await waitForMac().catch(() => {
    console.warn(
      "::warning::Preview lookup unavailable, using normal release checks"
    )
  })
  if (failed) throw Error(`Required compilation failed: ${failed}`)
} else if (["warmup", "admit"].includes(process.argv[2])) {
  const start = await allowWarmup(process.argv[2] === "admit").catch(() => {
    console.warn(
      "::warning::Could not verify Mac availability, deferring preview"
    )
    return false
  })
  if (!start)
    console.log(
      "[release-preview] Mac slots reserved for release or newer push"
    )
  output("start", String(start))
} else throw Error("Unexpected macOS scheduling mode")
