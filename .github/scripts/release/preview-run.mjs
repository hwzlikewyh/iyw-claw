import { setTimeout as delay } from "node:timers/promises"
import { github } from "./github-assets.mjs"
import { failedInput, readJobs, rustPassed } from "./release-jobs.mjs"

const env = process.env
const repo = env.GITHUB_REPOSITORY
const requestTimeout = 15_000
const minute = 60_000
const pollInterval = 60_000
const inputPollInterval = 15_000
const startGrace = 10 * minute
const compileLimits = { Windows: 125, Linux: 100, macOS: 185 }

export function actionsApi(path) {
  return github(`repos/${repo}/actions/${path}`, [], {
    timeout: requestTimeout,
  })
}

export function trustedPreview(run) {
  return (
    run?.event === "push" &&
    run.head_branch === "main" &&
    run.path === ".github/workflows/build-cache-probe.yml" &&
    run.repository?.full_name === repo &&
    run.head_repository?.full_name === repo
  )
}

export function findPreview() {
  if (
    env.GITHUB_EVENT_NAME !== "workflow_dispatch" ||
    env.GITHUB_REF !== "refs/heads/main" ||
    env.GITHUB_WORKFLOW !== "Release"
  )
    return
  const runs = actionsApi(
    `workflows/build-cache-probe.yml/runs?branch=main&event=push&head_sha=${env.GITHUB_SHA}&per_page=1`
  )
  const run = runs.workflow_runs[0]
  if (!trustedPreview(run) || run.head_sha !== env.GITHUB_SHA) return
  return { run, jobs: previewJobs(run.id) }
}

function previewJobs(runId) {
  return actionsApi(`runs/${runId}/jobs?filter=latest&per_page=100`).jobs
}

export async function followPreview(match, options) {
  const { run } = match
  const { jobName, expected, timeout } = options
  const started = Date.now()
  let jobs = match.jobs
  let announced = false
  let checkPassed = !options.ready
  while (Date.now() - started < timeout) {
    const job = jobs.find((item) => item.name === jobName)
    if (!job) return
    const step = job.steps?.find((item) => item.name === expected)
    if (step?.conclusion === "failure") return { failure: job.html_url }
    if (job.status === "completed") return { job, step }
    if (options.ready && step?.conclusion === "cancelled") return
    if (!checkPassed) {
      const releaseJobs = readJobs()
      const failed = failedInput(releaseJobs)
      if (failed) return { failure: failed.html_url }
      checkPassed = rustPassed(releaseJobs)
    }
    if (
      !step &&
      job.steps?.some(
        (item) =>
          item.name.startsWith(options.prefix) && item.status !== "queued"
      )
    )
      return
    if (!step && Date.now() - started >= startGrace) return
    if (options.ready && step?.conclusion === "success") {
      const artifact = options.ready(run.id)
      if (artifact) return { artifact }
      const save = job.steps?.find(
        (item) => item.name === "Preserve compiled desktop executable"
      )
      if (save?.status === "completed" && save.conclusion !== "success") return
    }
    if (!announced) {
      console.log(`[release-preview] waiting for ${jobName}: ${job.html_url}`)
      announced = true
    }
    await delay(options.ready ? pollInterval : inputPollInterval)
    jobs = previewJobs(run.id)
  }
  console.warn(
    `::warning::Preview wait timed out for ${jobName}. Building locally.`
  )
}

export async function waitForExecutable(target, tree, name) {
  const match = findPreview()
  if (!match) return
  const jobName = `Compile ${target}`
  const expected = `Compile application ${tree} ${name}`
  const job = match.jobs.find((item) => item.name === jobName)
  if (!job || !["in_progress", "completed"].includes(job.status)) return
  const current = job.steps?.find((step) =>
    step.name.startsWith("Compile application ")
  )
  if (current?.status === "in_progress" && current.name !== expected) return
  if (
    !match.jobs.some((item) =>
      item.steps?.some(
        (step) =>
          step.name === `Compile frontend ${tree}` &&
          step.conclusion === "success"
      )
    )
  )
    return
  const ready = (runId) => {
    const { artifacts } = actionsApi(`runs/${runId}/artifacts?name=${name}`)
    return artifacts.find(
      (item) =>
        item.name === name &&
        !item.expired &&
        /^sha256:[a-f0-9]{64}$/.test(item.digest) &&
        item.workflow_run?.id === runId &&
        item.workflow_run.head_sha === env.GITHUB_SHA
    )
  }
  const result = await followPreview(match, {
    jobName,
    expected,
    ready,
    prefix: "Compile application ",
    timeout: compileLimits[env.RUNNER_OS] * minute,
  })
  if (result?.failure || result?.artifact) return result
  return { artifact: ready(match.run.id) }
}
