import { github } from "./github-assets.mjs"

const { GITHUB_REPOSITORY: repo, GITHUB_RUN_ID: runId } = process.env
const endpoint = `repos/${repo}/actions/runs/${runId}/jobs?filter=latest&per_page=100`
const requestTimeout = 15_000
const checks = new Set(["Check desktop Rust", "check-desktop"])

export function readJobs() {
  return github(endpoint, [], { timeout: requestTimeout }).jobs
}

export function failedInput(jobs, required) {
  return jobs.find(
    (job) =>
      (checks.has(job.name) || job.name === required) &&
      job.status === "completed" &&
      !["success", "skipped"].includes(job.conclusion)
  )
}

export function rustPassed(jobs) {
  return jobs.some(
    (job) => checks.has(job.name) && job.conclusion === "success"
  )
}
