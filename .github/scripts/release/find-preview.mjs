import { appendFileSync } from "node:fs"
import { github } from "./github-assets.mjs"

const env = process.env
const repo = env.GITHUB_REPOSITORY
const base = `repos/${repo}/actions`
const api = (path) => github(`${base}/${path}`, [], { timeout: 15_000 })
const output = (key, value) =>
  appendFileSync(env.GITHUB_OUTPUT, `${key}=${value}\n`)

function findPreview() {
  const runs = api(
    `workflows/build-cache-probe.yml/runs?branch=main&event=push&head_sha=${env.GITHUB_SHA}&per_page=1`
  )
  const run = runs.workflow_runs[0]
  if (
    !run ||
    run.event !== "push" ||
    run.head_branch !== "main" ||
    run.path !== ".github/workflows/build-cache-probe.yml" ||
    run.repository.full_name !== repo ||
    run.head_repository?.full_name !== repo ||
    run.head_sha !== env.GITHUB_SHA
  )
    return
  const { jobs } = api(`runs/${run.id}/jobs?filter=latest&per_page=100`)
  return { run, jobs }
}

function findFrontend(run) {
  const name = `cache-probe-frontend-${env.RELEASE_TREE}`
  const { artifacts } = api(`runs/${run.id}/artifacts?name=${name}`)
  return artifacts.find(
    (item) =>
      item.name === name &&
      !item.expired &&
      item.workflow_run?.id === run.id &&
      /^sha256:[a-f0-9]{64}$/.test(item.digest)
  )
}

function checkSteps(jobs) {
  const checks = new Set(
    ["Compile frontend", "Compile application", "Check desktop Rust"].map(
      (label) => `${label} ${env.RELEASE_TREE}`
    )
  )
  for (const job of jobs) {
    const step = job.steps?.find((item) => checks.has(item.name))
    if (step?.conclusion === "failure")
      throw new Error(
        `${job.name} failed for this release source. Fix the error or rerun ${job.html_url}`
      )
    if (job.conclusion !== "success" || step?.conclusion !== "success") continue
    if (job.name === "Check desktop Rust") output("rust_checked", "true")
  }
}

function selectPreview() {
  let match
  try {
    match = findPreview()
  } catch {
    console.warn("::warning::Preview lookup unavailable. Building from source.")
  }
  if (!match) return
  const { run, jobs } = match
  checkSteps(jobs)
  if (
    !jobs.some((job) => job.name === "frontend" && job.conclusion === "success")
  )
    return
  let artifact
  try {
    artifact = findFrontend(run)
  } catch {
    console.warn(
      "::warning::Frontend preview unavailable. Building from source."
    )
  }
  if (!artifact) return
  output("frontend_id", artifact.id)
  output("frontend_digest", artifact.digest)
  console.log(
    `[release-preview] matched ${run.html_url} for tree ${env.RELEASE_TREE}`
  )
}

if (
  env.GITHUB_EVENT_NAME === "workflow_dispatch" &&
  env.GITHUB_REF === "refs/heads/main"
)
  selectPreview()
