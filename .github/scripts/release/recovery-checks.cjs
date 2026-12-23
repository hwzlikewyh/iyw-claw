/* eslint-disable @typescript-eslint/no-require-imports */
const verifySource = require("./verified-release-source.cjs")
const pollInterval = 30_000
const armBuild = "build-macos-arm64 / Build macOS arm64"
const legacyArmBuild = "build-tauri / Build macOS arm64"
const intelBuild = "build-macos-x64 / Build macOS x64"
const intelRetry = "retry-macos-x64 / Build macOS x64"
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

function armBuildName(jobs) {
  return jobs.some((job) => job.name === armBuild) ? armBuild : legacyArmBuild
}

// 只允许 GitHub 明确报告未取得执行机的任务补建，已执行过任何步骤都不得重试。
function unassigned(job, sha, attempt) {
  return (
    job.head_sha === sha &&
    job.run_attempt === attempt &&
    job.status === "completed" &&
    job.conclusion === "cancelled" &&
    !job.runner_id &&
    !job.runner_name &&
    job.steps?.length === 0
  )
}

async function confirmAllocationFailure(github, repo, job) {
  const { data } = await github.request(
    "GET /repos/{owner}/{repo}/check-runs/{check_run_id}/annotations",
    { ...repo, check_run_id: job.id }
  )
  const confirmed = data.some(
    (note) =>
      note.annotation_level === "failure" && note.message === noHostedRunner
  )
  if (!confirmed)
    throw Error("Hosted runner allocation failure was not confirmed")
}

async function checkIntelRunner({ github, context }) {
  const jobs = await jobsFor(github, context.repo, context.runId)
  const original = jobs.filter((job) => job.name === intelBuild)
  const job = original[0]
  const attempt = Number(process.env.GITHUB_RUN_ATTEMPT)
  if (original.length !== 1 || !unassigned(job, context.sha, attempt))
    throw Error("Intel build did not qualify for runner recovery")
  await confirmAllocationFailure(github, context.repo, job)
  console.log(`[release-recovery] retrying unassigned Intel job ${job.id}`)
}

// 仅为未获原生执行机的任务切换宿主，输出仍锁定 aarch64-apple-darwin。
async function repairRunner({ github, repo, run, original }) {
  if (
    !original.labels?.includes("macos-15") ||
    !unassigned(original, run.head_sha, run.run_attempt)
  )
    return "macos-15"
  await confirmAllocationFailure(github, repo, original)
  console.log(`[release-recovery] retrying ARM64 job ${original.id} on Intel`)
  return "macos-15-intel"
}

function checkOriginalSigning(jobs) {
  const required = [
    "build-windows (x86_64-pc-windows-msvc) / sign",
    "verify-windows-installers / Verify installed x86_64-pc-windows-msvc",
  ]
  for (const name of required) {
    if (jobs.find((job) => job.name === name)?.conclusion !== "success")
      throw Error(
        `Original Windows signing or installation is incomplete: ${name}`
      )
  }
}

function intelBuildName(jobs) {
  const original = jobs.find((job) => job.name === intelBuild)
  const decision = jobs.find((job) => job.name === "confirm-macos-x64")
  return original?.conclusion === "cancelled" &&
    decision?.conclusion === "success"
    ? intelRetry
    : intelBuild
}

function failedBuild(job, jobs) {
  if (job?.status !== "completed" || job.conclusion === "success") return false
  // 重签和原构建可并行，先等调度判定。缺少成功任务仍不能通过最终检查。
  if (job.name === intelBuild && job.conclusion === "cancelled") {
    return Boolean(jobs.find((j) => j.name === "confirm-macos-x64")?.conclusion)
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
  for (const name of originalInputs) {
    if (jobs.find((job) => job.name === name)?.conclusion !== "success")
      throw Error(`Required original job has not succeeded: ${name}`)
  }
  const name = armBuildName(jobs)
  const original = jobs.find((job) => job.name === name)
  if (!["failure", "cancelled", "timed_out"].includes(original?.conclusion))
    throw Error("Only a failed macOS ARM64 build can be repaired")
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
  return { jobs, runner: await repairRunner({ github, repo, run, original }) }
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
  checkIntelRunner,
  checkOriginalSigning,
  checkRepair,
  waitForBuild,
  checkAssets,
}
