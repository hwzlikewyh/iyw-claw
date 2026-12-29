import { execFileSync } from "node:child_process"
import { appendFileSync, readFileSync, writeFileSync } from "node:fs"
import { requireDraft, sha256, uploadDraftFile } from "./github-assets.mjs"
import releaseContext from "./release-context.cjs"

const env = process.env
const source = env.GITHUB_SHA
const { version } = JSON.parse(readFileSync("package.json", "utf8"))
const context = {
  repo: env.GITHUB_REPOSITORY,
  releaseId: env.RELEASE_ID,
  tag: releaseContext.releaseTag(version, true, source),
}
const draft = requireDraft(context)
if (env.RELEASE_TAG !== context.tag || !draft.prerelease || draft.target_commitish !== source)
  throw new Error("GPUI draft does not match the current source")

const windows = ["setup.exe", "bootstrapper.exe", "app-payload.zip"].flatMap((suffix) => {
  const name = `iyw-claw_${version}_x64-${suffix}`
  return [name, `${name}.sig`]
})
const unix = env.WINDOWS_ONLY === "true" ? [] : [
  "amd64.deb", "arm64.deb", "x86_64.dmg", "arm64.dmg",
].map((suffix) => `iyw-claw-gpui_${version}_${suffix}`)

const checksums = new Map()
for (const name of [...windows, ...unix]) {
  const digest = await sha256(`dist/${name}`)
  if (windows.includes(name)) {
    const asset = draft.assets.find((item) => item.name === name)
    if (asset?.state !== "uploaded" || asset.digest !== `sha256:${digest}`)
      throw new Error(`Signed Windows asset mismatch: ${name}`)
  } else {
    const checksum = readFileSync(`dist/${name}.sha256`, "utf8").trim()
    if (checksum !== `${digest}  ${name}`) throw new Error(`Invalid checksum: ${name}`)
  }
  checksums.set(name, digest)
}

// 独立向导在测试版公开后可直接联网安装，完整包同时支持本地验签。
const wizard = `iyw-claw-gpui_${version}_windows-x64.zip`
const files = windows.filter((name) => !name.includes("-setup.exe"))
execFileSync("zip", ["-0", "-q", wizard, ...files], { cwd: "dist" })
checksums.set(wizard, await sha256(`dist/${wizard}`))
for (const name of [wizard, ...unix]) await uploadDraftFile(context, `dist/${name}`)
const manifest = "SHA256SUMS.txt"
const lines = [...checksums].map(([name, digest]) => `${digest}  ${name}`)
writeFileSync(`dist/${manifest}`, lines.join("\n") + "\n")
await uploadDraftFile(context, `dist/${manifest}`)
checksums.set(manifest, await sha256(`dist/${manifest}`))

const assets = requireDraft(context).assets
const summary = [
  `## [GPUI ${version}](${draft.html_url})`, "", `Source \`${source}\``, "",
  `测试版公开后，Windows x64 用户可直接运行 \`iyw-claw_${version}_x64-bootstrapper.exe\` 联网安装。`,
  `使用随附应用包时，解压 \`${wizard}\`，运行其中的向导。`, "",
]
for (const [name, digest] of checksums) {
  const asset = assets.find((item) => item.name === name)
  if (asset?.state !== "uploaded" || asset.digest !== `sha256:${digest}`)
    throw new Error(`Draft verification failed: ${name}`)
  summary.push(`- ${name} · ${asset.size} bytes · \`${digest}\``)
}
appendFileSync(env.GITHUB_STEP_SUMMARY, summary.join("\n") + "\n")
