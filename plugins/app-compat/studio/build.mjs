import { execFileSync } from "node:child_process"
import {
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  realpathSync,
  writeFileSync,
} from "node:fs"
import { dirname, join, resolve, relative, isAbsolute, sep } from "node:path"
import { fileURLToPath } from "node:url"
import { replaceOnce } from "../patches.mjs"
import { minimumClientVersion } from "../../../src-tauri/experts/skills/plugin-creator/scripts/native-plugin/client-version.mjs"
import { packStudio } from "./pack.mjs"

const here = dirname(fileURLToPath(import.meta.url))
const sourceCommit = "42da084c6139ebec6c27dc2ccce3b62ecc484b1b"
const version = "0.6.3"
const read = (path) => readFileSync(path, "utf8")
const json = (path) => JSON.parse(read(path))
const output = (file, body) => {
  mkdirSync(dirname(file), { recursive: true })
  if (file.endsWith(".mjs"))
    execFileSync(process.execPath, ["--input-type=module", "--check"], {
      input: body,
      windowsHide: true,
    })
  writeFileSync(file, body, { flag: "wx" })
}
const copy = (src, dest) =>
  cpSync(src, dest, { recursive: true, force: false, errorOnExist: true })

function inside(parent, child) {
  const key = relative(parent, child)
  return !isAbsolute(key) && key !== ".." && !key.startsWith(".." + sep)
}

function prepare(src, work, old) {
  const commit = execFileSync("git", ["-C", src, "rev-parse", "HEAD"], {
    encoding: "utf8",
    windowsHide: true,
  }).trim()
  if (commit !== sourceCommit) throw Error("Use the exact v0.6.3 source tree")
  execFileSync(
    "git",
    [
      "-C",
      src,
      "diff",
      "--exit-code",
      "HEAD",
      "--",
      "plugins",
      "packages/openfilm",
    ],
    { windowsHide: true }
  )
  const module = join(src, "packages/openfilm"),
    dist = join(work, "packages/openfilm")
  const meta = json(join(module, "package.json")),
    prior = json(join(old, ".iyw-plugin.json"))
  if (
    meta.version !== version ||
    meta.license !== "MIT" ||
    prior.name !== "iyw-openfilm" ||
    prior.version !== "0.3.12"
  )
    throw Error("Studio source versions changed")
  for (const path of [
    "pnpm-lock.yaml",
    "packages/openfilm/package.json",
    "packages/openfilm/product.json",
  ]) {
    if (
      read(join(src, path)).replaceAll("\r", "") !==
      read(join(work, path)).replaceAll("\r", "")
    )
      throw Error("Inconsistent UI source " + path)
  }
  return { module, dist, meta, prior, src, old }
}

function session(old) {
  const adapter = "src/fusion-session.mjs"
  let code = read(join(old, adapter)).replaceAll("\r\n", "\n")
  code = replaceOnce(
    code,
    "if (!env.OPENFILM_HOME && env.IYW_PLUGIN_DATA_ROOT &&",
    "if (env.IYW_PLUGIN_DATA_ROOT &&"
  )
  code = replaceOnce(
    code,
    "isAbsolute(project) && existsSync(join(project, 'film.html'))",
    'isAbsolute(project) && (existsSync(join(project,"film.html")) || existsSync(join(project,".openfilm","id")))'
  )
  // 旧技能只能恢复当前账号的项目，不能按目录猜测其它账号。
  code = replaceOnce(
    code,
    "const accounts = join(storage, 'plugin-data', 'iyw-openfilm');",
    [
      "const hash = process.env.IYW_PLUGIN_ACCOUNT_HASH;",
      "  if (!/^[a-f0-9]{64}$/.test(hash ?? '')) return false;",
      "  const accounts = join(process.env.IYW_PLUGIN_DATA_ROOT || join(storage,'plugin-data'), 'iyw-openfilm');",
    ].join("\n")
  )
  code = replaceOnce(
    code,
    "if (!existsSync(studio)) continue;",
    "if (!existsSync(studio)) return false;"
  )
  return replaceOnce(
    code,
    "for (const account of readdirSync(accounts).filter((name) => /^[a-f0-9]{64}$/.test(name))) {",
    "{ const account = hash;"
  )
}

function skills({ src, old, dest }) {
  const target = join(dest, "skills/openfilm")
  const helper = "skills/openfilm/bin/studio.mjs"
  output(join(target, "SKILL.md"), read(join(here, "guide.md")))
  const entry = replaceOnce(
    read(join(old, helper)),
    "await bindPanel(root);",
    'await bindPanel(root);\nprocess.env.IYW_STUDIO_SKILL="1";'
  )
  output(join(dest, helper), entry)
  const panel = "skills/openfilm/bin/panel.mjs"
  const bridge = replaceOnce(
    read(join(old, panel)),
    "'canvas', 'look', 'render'",
    "'canvas', 'film', 'look', 'render'"
  )
  output(
    join(dest, panel),
    replaceOnce(bridge, "当前会话右侧的 OpenFilm", "当前会话中的原助理剪辑台")
  )
  for (const name of ["film", "canvas", "media"]) {
    copy(
      join(src, "plugins", name, "skills", name),
      join(target, "references", name)
    )
  }
}

function files(ctx) {
  const { module, dest, dist, old } = ctx
  for (const f of [
    "LICENSE",
    "TRADEMARK.md",
    "THIRD_PARTY_NOTICES.md",
    "licenses",
  ])
    copy(join(module, f), join(dest, f))
  const home = "studio/ui/dist/index.html"
  if (!read(join(dist, home)).includes("<title>原助理剪辑台</title>"))
    throw Error("Run ui.mjs and rebuild Studio first")
  copy(join(dist, home), join(dest, home))
  copy(join(here, "entry.mjs"), join(dest, "bin/openfilm.mjs"))
  copy(join(here, "engine.mjs"), join(dest, "bin/engine.mjs"))
  output(join(dest, "src/fusion-session.mjs"), session(old))
  skills(ctx)
  packStudio(ctx)
}

function build([source, ui, baseline, parent, minimum]) {
  if (!minimum)
    throw Error(
      "build.mjs <v0.6.3-checkout> <built-checkout> <iyw-openfilm-0.3.12> <new-parent> <min-client-version>"
    )
  const minClientVersion = minimumClientVersion(minimum)
  const ctx = prepare(...[source, ui, baseline].map((p) => realpathSync(p)))
  const dest = resolve(parent, ctx.prior.name)
  if (
    existsSync(dest) ||
    [source, ui, baseline].some((p) => inside(realpathSync(p), dest))
  )
    throw Error("Choose a new folder outside all inputs")
  const write = (path, data) =>
    output(join(dest, path), JSON.stringify(data, null, 2) + "\n")
  files({ ...ctx, dest })
  write(".iyw-plugin.json", { ...ctx.prior, version, minClientVersion })
  write("PROVENANCE.json", {
    upstream: "https://github.com/openfilm/openfilm",
    sourceCommit,
    version,
    license: "MIT",
    adapter: "原助理剪辑台",
    previous: ctx.prior.version,
    dependencies: ctx.meta.dependencies,
  })
  output(join(dest, "IYW_COMPAT_CHANGES.md"), read(join(here, "changes.md")))
  const check = resolve(
    here,
    "../../../src-tauri/experts/skills/plugin-creator/scripts/validate_plugin_preparation.mjs"
  )
  execFileSync(process.execPath, [check, dest], {
    stdio: "inherit",
    windowsHide: true,
  })
}

build(process.argv.slice(2))
