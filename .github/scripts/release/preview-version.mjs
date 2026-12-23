import { execFileSync } from "node:child_process"
import { appendFileSync, readFileSync } from "node:fs"

const env = process.env
const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim()
const { version } = JSON.parse(readFileSync("package.json", "utf8"))
const stable = /^(\d+\.\d+)\.(\d+)$/.exec(version)
const preview =
  env.GITHUB_EVENT_NAME === "push" && env.GITHUB_REF === "refs/heads/main"

if (preview && stable) {
  if (git("rev-parse", "HEAD") !== env.GITHUB_SHA)
    throw new Error("Preview checkout differs from the triggering commit")
  const next = `${stable[1]}.${BigInt(stable[2]) + 1n}`
  execFileSync(process.execPath, ["scripts/set-version.mjs", next], {
    stdio: "inherit",
  })
  git(
    "add",
    "--",
    "package.json",
    "src-tauri/Cargo.toml",
    "src-tauri/Cargo.lock",
    "src-tauri/tauri.conf.json"
  )
}

const tree = git("write-tree")
appendFileSync(env.GITHUB_OUTPUT, `tree=${tree}\n`)
appendFileSync(env.GITHUB_ENV, `IYW_PREVIEW_TREE=${tree}\n`)
console.log(`[release-preview] source tree ${tree}`)
