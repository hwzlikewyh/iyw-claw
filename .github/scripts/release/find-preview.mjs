import { appendFileSync } from "node:fs"
import { completedPreview } from "./compatible-preview.mjs"
import {
  actionsApi,
  compilationTimedOut,
  findPreview,
  followPreview,
} from "./preview-run.mjs"

const env = process.env
const waitMinutes = { frontend: 10, check: 20 }
const output = (key, value) =>
  appendFileSync(env.GITHUB_OUTPUT, `${key}=${value}\n`)

async function findFrontend(run) {
  const name = `cache-probe-frontend-${env.RELEASE_TREE}`
  const { artifacts } = await actionsApi(
    `runs/${run.id}/artifacts?name=${name}`
  )
  return artifacts.find(
    (item) =>
      item.name === name &&
      !item.expired &&
      item.workflow_run?.id === run.id &&
      /^sha256:[a-f0-9]{64}$/.test(item.digest)
  )
}

async function checkSteps(jobs) {
  const checks = new Set(
    ["Compile frontend", "Compile application", "Check desktop Rust"].map(
      (label) => `${label} ${env.RELEASE_TREE}`
    )
  )
  for (const job of jobs) {
    const step = job.steps?.find(
      (item) =>
        checks.has(item.name) ||
        item.name.startsWith(
          `Compile application ${env.RELEASE_TREE} compiled-desktop-`
        )
    )
    if (step?.conclusion === "failure") {
      if (
        step.name.startsWith("Compile application ") &&
        (await compilationTimedOut(job, step))
      ) {
        console.warn(
          `::warning::Preview timed out, compiling in Release: ${job.html_url}`
        )
        continue
      }
      throw new Error(
        `${job.name} failed for this release source. Fix the error or rerun ${job.html_url}`
      )
    }
    if (job.conclusion !== "success" || step?.conclusion !== "success") continue
    if (job.name === "Check desktop Rust") output("rust_checked", "true")
  }
}

async function selectCompatible() {
  const prior = await completedPreview()
  if (!prior) return
  output("frontend_id", prior.frontend.id)
  output("frontend_digest", prior.frontend.digest)
  output("desktop_preview", JSON.stringify(prior.match))
  console.log(
    `[release-preview] release-only changes, verified preview ${prior.match.run} tree ${prior.match.tree}`
  )
}

function waitForInput(match, mode) {
  const frontend = mode === "frontend"
  const prefix = frontend ? "Compile frontend " : "Check desktop Rust "
  return followPreview(match, {
    jobName: frontend ? "frontend" : "Check desktop Rust",
    prefix,
    expected: prefix + env.RELEASE_TREE,
    timeout: waitMinutes[mode] * 60_000,
  })
}

function previewPassed(result) {
  if (result?.failure) throw new Error(`Preview failed: ${result.failure}`)
  return (
    result?.step?.conclusion === "success" &&
    result.job.conclusion === "success"
  )
}

async function selectPreview() {
  const mode = process.argv[2]
  let match
  let result
  try {
    match = await findPreview()
    if (!match && !mode) return await selectCompatible()
    if (match && waitMinutes[mode]) result = await waitForInput(match, mode)
  } catch {
    console.warn("::warning::Preview lookup unavailable. Building from source.")
    return
  }
  if (!match) return
  if (mode) {
    if (!previewPassed(result)) return
    await checkSteps([result.job])
    if (mode === "check") return
  } else await checkSteps(match.jobs)
  await selectFrontend(match, mode)
}

async function selectFrontend({ run, jobs }, mode) {
  if (
    !mode &&
    !jobs.some((job) => job.name === "frontend" && job.conclusion === "success")
  )
    return
  let artifact
  try {
    artifact = await findFrontend(run)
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
  await selectPreview()
