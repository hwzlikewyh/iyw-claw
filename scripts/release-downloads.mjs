import { execFile } from "node:child_process"
import { existsSync } from "node:fs"
import { join } from "node:path"
import { promisify } from "node:util"

const run = promisify(execFile)
const timeout = 10 * 60_000
const suffixes = [
  "x64-setup.exe",
  "x64-app-payload.zip",
  "x64-bootstrapper.exe",
  "amd64.AppImage",
  "arm64.AppImage",
  "x64.app.tar.gz",
  "aarch64.app.tar.gz",
]

function availablePairs(release, version) {
  if (release.tagName !== `v${version}` || release.isPrerelease) return []
  const names = new Set(
    release.assets
      .filter(
        (a) =>
          a.state === "uploaded" &&
          a.size > 0 &&
          /^sha256:[a-f0-9]{64}$/.test(a.digest)
      )
      .map((a) => a.name)
  )
  return suffixes.flatMap((suffix) => {
    const name = `iyw-claw_${version}_${suffix}`
    return names.has(name) && names.has(name + ".sig")
      ? [name, name + ".sig"]
      : []
  })
}

// 仅预取到本地。正式发布后仍逐项核对 GitHub 的最终长度和摘要。
export function createReleaseDownloads({ repo, version, directory }) {
  let pending
  const controller = new AbortController()
  const requested = new Set()
  function stage(release) {
    if (pending) return
    const files = availablePairs(release, version).filter(
      (name) => !requested.has(name) && !existsSync(join(directory, name))
    )
    if (!files.length) return
    for (const name of files) requested.add(name)
    const args = [
      "release",
      "download",
      `v${version}`,
      "--repo",
      repo,
      "--dir",
      directory,
      "--skip-existing",
      ...files.flatMap((file) => ["--pattern", file]),
    ]
    console.log(`[release] prefetching ${files.length} signed package files`)
    pending = run("gh", args, {
      windowsHide: true,
      timeout,
      signal: controller.signal,
    })
      .catch(() => {
        if (!controller.signal.aborted)
          console.warn(
            "[release] prefetch incomplete, retrying with the published release"
          )
      })
      .finally(() => {
        pending = undefined
      })
  }
  return { stage, finish: () => pending, stop: () => controller.abort() }
}
