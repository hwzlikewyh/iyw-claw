import { setTimeout as delay } from "node:timers/promises"
import { failedInput, readJobs } from "./release-jobs.mjs"

const required = process.argv[2]
const runId = process.env.GITHUB_RUN_ID
const limits = new Map([
  ["frontend", 20],
  ["prepare-frontend", 30],
  ["check-desktop", 65],
  ["Compile Windows x64 workbench", 180],
  ["Build GPUI installer wizard", 60],
])
if (!limits.has(required)) throw new Error("Invalid release input")
const timeout = limits.get(required) * 60_000
const pollInterval = 15_000
const failureLimit = 3
let lookupFailures = 0
const started = Date.now()

function lookup() {
  try {
    const jobs = readJobs().map((job) =>
      job.name === `windows / ${required}` ? { ...job, name: required } : job
    )
    lookupFailures = 0
    return jobs
  } catch {
    if (++lookupFailures >= failureLimit)
      throw new Error(
        `Unable to check ${required} for run ${runId}. Check Actions read permission.`
      )
    return []
  }
}

console.log(`[release] waiting for ${required} in run ${runId}`)
while (true) {
  const jobs = lookup()
  const failed = failedInput(jobs, required)
  if (failed)
    throw new Error(`${failed.name} ${failed.conclusion}: ${failed.html_url}`)
  if (jobs.some((job) => job.name === required && job.conclusion === "skipped"))
    throw new Error(`Required job ${required} was skipped in run ${runId}`)
  if (jobs.some((job) => job.name === required && job.conclusion === "success"))
    break
  if (Date.now() - started >= timeout)
    throw new Error(`Timed out waiting for ${required} in run ${runId}`)
  await delay(pollInterval)
}
