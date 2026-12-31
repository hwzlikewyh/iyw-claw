import { readFile, writeFile } from "node:fs/promises"
import path from "node:path"
import { restoreVendorFiles } from "./visual-vendor.mjs"
import { replaceOnce } from "./patches.mjs"

const workbench = [
  "## 原助理工作台",
  "",
  "先确认任务属于哪个项目和会话。切换项目后，已有任务的进度、文件和结果仍归发起项目。技能说明何时使用、何时跳过、需要的权限，以及用户能核实的成功证据。",
  "",
  "纯技能和连接器无需声明页面。页面插件保留会话入口，同一资源只声明一个启动入口。单会话、项目和独立页面分别使用 workbench-single-、workbench-project- 和 workbench-page- 前缀，旧包升级沿用原键。用户可选侧栏和首页，项目首页指向具体项目。默认在主窗口内打开，使用宿主导航和项目切换。",
  "",
  "空项目提供选择、导入或新建操作，不依赖上次消息。打开页面不能自动采集、创建文件或外发。仅使用宿主提供的身份，首次发送后接续草稿，已有正式内容优先。关闭前等待本页保存完成，失败时保留现场。模型和路由组显示可读名称及图标，不显示内部 ID。",
  "",
  "分别核验侧栏、首页、会话、草稿转正、并行项目、退出重开、失败恢复与撤权。连接器逐项区分工具可见、实际读取、保存后重开和定时执行。发布前检查上游、权限、最低已发布客户端和原受众，组织限定版本不得改为全市场。",
].join("\n")

async function authoring(root, slug) {
  const directory = path.join(root, "skills", slug)
  const entry = path.join(directory, "SKILL.md")
  const title =
    slug === "plugin-creator" ? "# 原助理插件制作" : "# Skill Creator"
  const text = await readFile(entry, "utf8")
  await writeFile(entry, replaceOnce(text, title, title + "\n\n" + workbench))
  if (slug !== "plugin-creator") return
  const spec = path.join(directory, "references/plugin-json-spec.md")
  const rule =
    "侧栏入口复用应用的 key 和已有资源 URI。启动页应独立加载，保留原会话入口。项目编辑器按宿主草稿和会话隔离，切换项目不重定向后台结果。最低客户端版本必须经过验证且已发布。"
  await writeFile(
    spec,
    (await readFile(spec, "utf8")).trimEnd() +
      "\n\n## 工作台入口\n\n" +
      rule +
      "\n"
  )
}

async function unity(root) {
  const note =
    "\n\n## 原助理适配\n\n本包只提供技能。先核对当前项目、编辑器与工具版本。安装组件、启动许可流程、改动项目和外发内容前分别确认授权。只读检查不代表编辑器、构建或运行已通过。\n"
  for (const name of ["unity-cli", "unity-setup"]) {
    const file = path.join(root, "skills", name, "SKILL.md")
    const text = (await readFile(file, "utf8"))
      .replaceAll("ZCode compatibility note", "原助理兼容说明")
      .replaceAll("blockers in ZCode.", "blockers in 原助理.")
    await writeFile(file, text.trimEnd() + note)
  }
}

function visualGuide(text) {
  const entry = "## Inline HTML output contract"
  const end = "## Exporting an existing visualization"
  if (text.indexOf(entry) < 0 || text.indexOf(end) < text.indexOf(entry))
    throw Error("Visualize guide changed")
  const mode =
    "## 原助理交付方式\n\n对话组件遵循当前会话声明的 ui-render 协议。原助理未提供上游专有的文件引用协议。需要离线交互页面时，将自包含的 HTML 片段写到当前项目，按下方流程导出，再用 Markdown 链接交付并核对主要交互。独立页面只使用随包的离线桥接，不能代用户发消息或调用模型。\n\n"
  if (
    text.indexOf("- Work silently") < 0 ||
    text.indexOf("- Work silently") > text.indexOf(entry)
  )
    throw Error("Review upstream introduction")
  const updated = replaceOnce(
    text,
    text.slice(text.indexOf("- Work silently"), text.indexOf(end)),
    mode
  )
  const section = "## 原助理 host compatibility"
  if (!updated.includes(section)) throw Error("Visualize API note missing")
  return (
    updated
      .slice(0, updated.indexOf(section))
      .replace(/^.*(?:sendFollowUpMessage|openExternal).*$/gm, "")
      .trimEnd() + "\n"
  )
}

async function visualize(root) {
  await restoreVendorFiles(path.join(root, "skills/visualize/assets/vendor"))
  const files = [
    "SKILL.md",
    "assets/standalone-host-bridge.js",
    "assets/standalone-shell.js",
    "scripts/render.py",
    "assets/visualize.html",
    "references/api.md",
  ]
  for (const file of files) {
    const target = path.join(root, "skills/visualize", file)
    let text = (await readFile(target, "utf8"))
      .replaceAll("\r", "")
      .replace(
        /https?:\/\/[^\s"'<>]+|ZCode|ZCODE|zcode/g,
        (part) =>
          ({ ZCode: "原助理", ZCODE: "IYW", zcode: "iyw" })[part] ?? part
      )
    if (file === "SKILL.md") text = visualGuide(text)
    if (file === "references/api.md")
      text =
        "此处是离线导出桥接的参考，仅使用 widgetState 和 setWidgetState。原助理对话内使用 ui-render 及其 getState、setState 与 suggest 接口。\n\n" +
        text
    await writeFile(target, text)
  }
}

export async function updateSkillText(root, slug) {
  if (slug.endsWith("-creator")) return authoring(root, slug)
  if (slug === "unity") return unity(root)
  if (slug === "visualize") return visualize(root)
}
