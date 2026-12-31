import {
  cp,
  lstat,
  mkdir,
  mkdtemp,
  readFile,
  realpath,
  rename,
  rm,
  writeFile,
} from "node:fs/promises"
import { execFileSync } from "node:child_process"
import { fileURLToPath } from "node:url"
import path from "node:path"
import { copyOfficeSkills } from "../office-ports/fork.mjs"
import { updateSkillText } from "./skill-text.mjs"
import { guideTargets, updateGuides } from "./tool-guides.mjs"

// 保留市场名称、技能路径和授权。宿主适配版本仅在有改动时递增。
const targets = [
  ["word", "0.2.5", "0.2.10", "documents/0.2.10"],
  ["powerpoint", "0.2.5", "0.2.10", "presentations/0.2.10"],
  ["excel", "0.2.5", "0.2.10", "spreadsheets/0.2.10"],
  ["pdf-tools", "0.2.6", "0.2.11", "pdf/0.2.11"],
  ["unity", "0.1.9", "0.1.10", "unity"],
  ["visualize", "0.1.4", "0.1.5", "visualize/0.1.2"],
  ["plugin-creator", "0.1.7", "0.1.8"],
  ["skill-creator", "0.1.4", "0.1.5"],
]
const validator = fileURLToPath(
  new URL(
    "../../src-tauri/experts/skills/plugin-creator/scripts/validate_plugin_preparation.mjs",
    import.meta.url
  )
)
const read = async (file) => JSON.parse(await readFile(file, "utf8"))
const save = (file, data) =>
  writeFile(file, JSON.stringify(data, null, 2) + "\n")
const copyOptions = {
  recursive: true,
  errorOnExist: true,
  force: false,
  filter: async (file) => {
    const stat = await lstat(file)
    if (stat.isSymbolicLink())
      throw Error("Source package must be self-contained")
    return !/^(?:__pycache__|.*\.pyc|.*\.test\.mjs)$/u.test(path.basename(file))
  },
}

async function upstream(base, spec) {
  const { snapshot, slug, version } = spec
  const source = path.join(base, snapshot)
  const name = snapshot.split("/")[0]
  const nativeVersion = slug === "unity" ? "0.1.6" : snapshot.split("/")[1]
  const meta = await read(path.join(source, ".zcode-plugin/plugin.json"))
  if (
    meta.name !== name ||
    meta.version !== nativeVersion ||
    !meta.license ||
    !meta.author?.name
  )
    throw Error("Review upstream version and license")
  const record = {
    upstream: "official-plugin-catalog",
    slug: name,
    nativeVersion,
    license: meta.license,
    author: meta.author.name,
    version,
  }
  return { source, record }
}

async function copySkills({ old, base, root }, spec) {
  const original = await read(path.join(old, "PROVENANCE.json"))
  if (!spec.snapshot) {
    await cp(path.join(old, "skills"), path.join(root, "skills"), copyOptions)
    return {
      ...original,
      version: spec.version,
      migration: "补充原助理工作台入口、模型展示、项目隔离与验收说明。",
    }
  }
  const { source, record } = await upstream(base, spec)
  if (spec.slug === "unity" || spec.slug === "visualize") {
    const files =
      spec.slug === "unity"
        ? ["skills", "README.md", "README_CN.md", "THIRD_PARTY_NOTICES.md"]
        : ["skills"]
    for (const file of files)
      await cp(path.join(source, file), path.join(root, file), copyOptions)
    return { ...record, migration: original.migration }
  }
  await copyOfficeSkills({
    source,
    fork: root,
    name: record.slug,
    skillsOnly: true,
  })
  return {
    ...record,
    source: record.upstream + "/" + record.slug + "@" + record.nativeVersion,
    transformations: [
      "保留技能、制作脚本及独立预检配置，面板入口由用户另行安装所需文档插件。",
    ],
  }
}

function validTools(other, slug) {
  if (slug !== "tripo-3d")
    return Object.values(other).every((items) => !items.length)
  const names = other.capabilities.map((c) => c.toolName).sort()
  return (
    !other.apps.length &&
    other.runtimes.length === 1 &&
    other.connectors.length === 1 &&
    other.connectors[0].key === slug &&
    names.join(",") === "tripo_image_to_3d,tripo_task_wait,tripo_text_to_3d"
  )
}

function validateSource(manifest, spec) {
  const { skills, ...other } = manifest.components
  if (
    manifest.name !== "iyw-" + spec.slug ||
    manifest.version !== spec.old ||
    !skills.length ||
    !validTools(other, spec.slug)
  )
    throw Error("Unexpected market source or tool declarations")
  for (const skill of skills) {
    if (
      !/^[a-z0-9-]+$/u.test(skill.key) ||
      skill.path !== "skills/" + skill.key ||
      skill.requiresConnectors.join(",") !==
        (spec.slug === "tripo-3d" ? spec.slug : "")
    )
      throw Error("Unexpected skill declaration")
  }
}

async function prepare(paths, spec, skills) {
  if (spec.guides) {
    await cp(paths.old, paths.root, copyOptions)
    const record = await read(path.join(paths.root, "PROVENANCE.json"))
    await updateGuides(paths.root, spec.slug, skills)
    return {
      ...record,
      version: spec.version,
      adaptation:
        "按原助理工作台校对技能入口、使用范围与结果核验。保留原工具、权限和上游版本。",
    }
  }
  await mkdir(paths.root)
  const record = await copySkills(paths, spec)
  await updateSkillText(paths.root, spec.slug)
  return record
}

async function build(paths, spec) {
  const { packages, base, output } = paths
  const name = "iyw-" + spec.slug
  const old = path.join(packages, name),
    target = path.join(output, name)
  const manifest = await read(path.join(old, ".iyw-plugin.json"))
  validateSource(manifest, spec)
  await lstat(target).then(
    () => {
      throw Error("Use an empty destination")
    },
    (e) => {
      if (e.code !== "ENOENT") throw e
    }
  )
  const tmp = await mkdtemp(path.join(output, ".skills-"))
  try {
    const root = path.join(tmp, name)
    const record = await prepare(
      { old, root, base },
      spec,
      manifest.components.skills
    )
    for (const skill of manifest.components.skills)
      await readFile(path.join(root, skill.path, "SKILL.md"))
    await save(path.join(root, ".iyw-plugin.json"), {
      ...manifest,
      version: spec.version,
    })
    await save(path.join(root, "PROVENANCE.json"), record)
    execFileSync(process.execPath, [validator, root], { windowsHide: true })
    await rename(root, target)
    console.log(name, spec.version, record.nativeVersion ?? record.source)
  } finally {
    if (
      path.dirname(tmp) === output &&
      path.basename(tmp).startsWith(".skills-")
    )
      await rm(tmp, { recursive: true, force: true })
  }
}

const [published, snapshots, destination] = process.argv.slice(2)
const guides = snapshots === "--guides"
if (!destination)
  throw Error(
    "Use skills.mjs <verified-packages> <upstream|--guides> <new-output>"
  )
const packages = await realpath(published),
  base = guides ? packages : await realpath(snapshots)
await mkdir(destination, { recursive: true })
const output = await realpath(destination)
for (const source of [packages, base]) {
  const r = path.relative(source, output)
  if (!r.startsWith(".." + path.sep) && !path.isAbsolute(r))
    throw Error("Use a separate output directory")
}
for (const [slug, old, version, snapshot] of guides ? guideTargets : targets)
  await build(
    { packages, base, output },
    { slug, old, version, snapshot, guides }
  )
