/* eslint-disable @typescript-eslint/no-require-imports */
const verifySource = require("./verified-release-source.cjs")
const pollInterval = 30_000
const minute = 60_000
const allocationWindow = 20 * minute
const pendingWindow = 270 * minute
const armBuild = "build-macos-arm64 / Build macOS arm64"
const legacyArmBuild = "build-tauri / Build macOS arm64"
const intelBuild = "build-macos-x64 / Build macOS x64"
const macBuilds = new Map([
  ["x64", intelBuild],
  ["arm64", armBuild],
])
const noHostedRunner =
  "The job was not acquired by Runner of type hosted even after multiple attempts"
const windowsBuild = "build-windows (x86_64-pc-windows-msvc) / build"
const originalInputs = [
  "prepare-release",
  "create-draft-release",
  "prepare-frontend",
  "check-desktop",
  "prepare-workers / Embedded runtime aarch64-apple-darwin",
  "build-tauri / Build Linux arm64",
  "build-tauri / Build Linux x64",
  windowsBuild,
]

async function jobsFor(github, repo, runId) {
  return github.paginate(github.rest.actions.listJobsForWorkflowRun, {
    ...repo,
    run_id: runId,
    per_page: 100,
  })
}

function macBuildName(jobs, arch) {
  const name = macBuilds.get(arch)
  const original = jobs.find((job) => job.name === name)
  const decision = jobs.find((job) => job.name === `confirm-macos-${arch}`)
  const retry = name.replace("build-macos-", "retry-macos-")
  if (
    original?.conclusion === "cancelled" &&
    decision?.conclusion === "success" &&
    jobs.some((job) => job.name === retry && job.conclusion !== "skipped")
  )
    return retry
  return name
}

function armBuildName(jobs) {
  return jobs.some((job) => job.name === armBuild)
    ? macBuildName(jobs, "arm64")
    : legacyArmBuild
}

function intelBuildName(jobs) {
  return macBuildName(jobs, "x64")
}

// 只允许同一次尝试中从未分到执行机的任务切换，不能覆盖已执行任务的产物。
function unassigned(job, run) {
  return (
    job.run_id === run.id &&
    job.head_sha === run.head_sha &&
    job.run_attempt === run.run_attempt &&
    job.status === "completed" &&
    job.conclusion === "cancelled" &&
    !job.runner_id &&
    !job.runner_name &&
    job.steps?.length === 0
  )
}

function allocationFailure(notes) {
  return notes.some(
    (note) =>
      note.annotation_level === "failure" && note.message === noHostedRunner
  )
}

async function confirmAllocationFailure(github, repo, job) {
  const { data } = await github.request(
    "GET /repos/{owner}/{repo}/check-runs/{check_run_id}/annotations",
    { ...repo, check_run_id: job.id }
  )
  if (!allocationFailure(data))
    throw Error("Hosted runner allocation failure was not confirmed")
}

function assigned(job) {
  return Boolean(job && (job.runner_id || job.runner_name || job.steps?.length))
}

// 不依赖被取消的任务。拿到执行机立即退出，排在前一轮相同架构之后的时间单独计算。
async function observeAssignment(read, name, warmup = false) {
  const limit = Date.now() + pendingWindow
  let deadline = Date.now() + allocationWindow
  while (Date.now() < Math.min(limit, deadline)) {
    const jobs = (await read()).filter((job) => job.name === name)
    const job = jobs[0]
    if (jobs.length > 1 || assigned(job)) return
    if (job?.status === "completed") return job
    const pending = warmup && job?.status === "pending"
    if (pending) deadline = Date.now() + allocationWindow
    await new Promise((resolve) =>
      setTimeout(resolve, pending ? minute : pollInterval)
    )
  }
  console.warn(`::warning::Could not confirm runner allocation for ${name}`)
}

async function checkMacRunner({ github, context, arch }) {
  if (!macBuilds.has(arch)) throw Error("Invalid macOS recovery target")
  const read = () => jobsFor(github, context.repo, context.runId)
  const job = await observeAssignment(read, macBuilds.get(arch))
  const expected = {
    id: context.runId,
    head_sha: context.sha,
    run_attempt: Number(process.env.GITHUB_RUN_ATTEMPT),
  }
  if (!job || !unassigned(job, expected)) return
  await confirmAllocationFailure(github, context.repo, job)
  const runner =
    arch === "arm64" && job.labels?.includes("macos-15-intel")
      ? "macos-15"
      : "macos-15-intel"
  console.log(
    `[release-recovery] retrying unassigned ${arch} job ${job.id} on ${runner}`
  )
  return runner
}

// 仅为未获原生执行机的任务切换宿主，输出仍锁定 aarch64-apple-darwin。
async function repairRunner({ github, repo, run, original }) {
  if (!original.labels?.includes("macos-15") || !unassigned(original, run))
    return "macos-15"
  await confirmAllocationFailure(github, repo, original)
  console.log(`[release-recovery] retrying ARM64 job ${original.id} on Intel`)
  return "macos-15-intel"
}

function checkOriginalSigning(jobs) {
  requireSuccessfulJobs(jobs, [
    "build-windows (x86_64-pc-windows-msvc) / sign",
    "verify-windows-installers / Verify installed x86_64-pc-windows-msvc",
  ])
}

function requireSuccessfulJobs(jobs, required) {
  for (const name of required) {
    if (jobs.find((job) => job.name === name)?.conclusion !== "success")
      throw Error(`Required original job has not succeeded: ${name}`)
  }
}

function failedBuild(job, jobs) {
  if (job?.status !== "completed" || job.conclusion === "success") return false
  // 重签和原构建可并行，先等调度判定。缺少成功任务仍不能通过最终检查。
  if (
    job.conclusion === "cancelled" &&
    [armBuild, intelBuild].includes(job.name)
  ) {
    const arch = job.name === armBuild ? "arm64" : "x64"
    return Boolean(
      jobs.find((j) => j.name === `confirm-macos-${arch}`)?.conclusion
    )
  }
  return true
}

async function checkRepair({ github, context, run, source, release }) {
  const repo = context.repo
  if (
    context.ref !== "refs/heads/main" ||
    run.head_repository?.full_name !== `${repo.owner}/${repo.repo}` ||
    release.prerelease ||
    release.target_commitish !== source
  )
    throw Error("Expected a main-branch recovery for the original stable draft")
  await verifySource({ github, repo, run, source, tagged: source })
  const jobs = await jobsFor(github, repo, run.id)
  requireSuccessfulJobs(jobs, originalInputs)
  const original = failedArmJob(jobs, run)
  await checkFrontend(github, repo, run)
  return { jobs, runner: await repairRunner({ github, repo, run, original }) }
}

function failedArmJob(jobs, run) {
  const name = armBuildName(jobs)
  const original = jobs.find((job) => job.name === name)
  if (
    original?.conclusion === "cancelled" &&
    name === armBuild &&
    run.status !== "completed" &&
    !failedBuild(original, jobs)
  )
    throw Error("Wait for the original ARM64 recovery decision")
  if (!["failure", "cancelled", "timed_out"].includes(original?.conclusion))
    throw Error("Only a failed macOS ARM64 build can be repaired")
  return original
}

async function checkFrontend(github, repo, run) {
  const files = await github.paginate(
    github.rest.actions.listWorkflowRunArtifacts,
    { ...repo, run_id: run.id, per_page: 100 }
  )
  const frontend = files.filter((file) => file.name === "release-frontend-out")
  if (
    frontend.length !== 1 ||
    frontend[0].expired ||
    frontend[0].workflow_run?.head_sha !== run.head_sha ||
    !/^sha256:[a-f0-9]{64}$/.test(frontend[0].digest)
  )
    throw Error("Original Release frontend is missing, expired or ambiguous")
}

async function waitForBuild({ github, context, runId, core }) {
  const required = ["verify-macos-x64-installer / verify"]
  if (process.env.ARM64_REPAIRED === "true") required.push(...originalInputs)
  else required.push(windowsBuild)
  for (;;) {
    const jobs = await jobsFor(github, context.repo, runId)
    const names =
      process.env.ARM64_REPAIRED === "true"
        ? required
        : [...required, armBuildName(jobs)]
    const selected = [...names, intelBuildName(jobs)].map((name) =>
      jobs.find((job) => job.name === name)
    )
    const failed = selected.find((job) => failedBuild(job, jobs))
    if (failed) throw Error(`${failed.name} failed`)
    if (selected.every((job) => job?.conclusion === "success")) return
    const { data } = await github.rest.actions.getWorkflowRun({
      ...context.repo,
      run_id: runId,
    })
    if (data.status === "completed")
      throw Error("Original build lacks required platform verification")
    core.info("Waiting for original macOS build and installation checks")
    await new Promise((resolve) => setTimeout(resolve, pollInterval))
  }
}

function checkAssets(release) {
  const version = release.tag_name.slice(1)
  const signed = ["x64-app-payload.zip", "x64-bootstrapper.exe"]
  const extra = []
  if (process.env.ARM64_REPAIRED === "true") {
    signed.push("aarch64.app.tar.gz", "arm64.deb")
    extra.push("x64.dmg", "aarch64.dmg")
  }
  const suffixes = signed.flatMap((file) => [file, `${file}.sig`])
  for (const suffix of [...suffixes, ...extra]) {
    const name = `iyw-claw_${version}_${suffix}`
    const matches = release.assets.filter((asset) => asset.name === name)
    if (
      matches.length !== 1 ||
      matches[0].state !== "uploaded" ||
      !(matches[0].size > 0) ||
      !/^sha256:[a-f0-9]{64}$/.test(matches[0].digest)
    )
      throw Error(`Missing verified release asset: ${name}`)
  }
}

module.exports = {
  armBuildName,
  intelBuildName,
  checkMacRunner,
  observeAssignment,
  allocationFailure,
  unassigned,
  checkOriginalSigning,
  checkRepair,
  waitForBuild,
  checkAssets,
}
